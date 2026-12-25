//! The app, when one is connected: what it asks of the service, and what the service asks of it.
//! Both ends of `apps/desktop/src/service/protocol.ts`, over the messages of
//! `packages/rpc-electron/src/peer.ts`. The service outlives the app for a user who chose that,
//! with a tray icon to say so.

use crate::database::Library;
use crate::wire::{read_frame, write_frame, MAX_FRAME_BYTES};
use crate::worker::background;
use crate::{inbox, log, queue, receiver, screenshots};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::OsString;
use std::io;
use std::process::Stdio;
use std::rc::Rc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::{oneshot, watch, Notify};
use tokio::task::{AbortHandle, JoinSet};

/// How long an app that just left has to come back, and a new service to hear from one.
const RECONNECT: Duration = Duration::from_secs(10);
const FIRST_APP: Duration = Duration::from_secs(30);
/// How long the service stays after the last AI tool or command, for its next one.
const AGENT_LINGER: Duration = Duration::from_secs(3 * 60);
/// How long an app that was told to quit has to finish.
const QUIT: Duration = Duration::from_secs(30);
const MOST_TRAY_STARTS: usize = 3;

type Returned = Result<Value, String>;

struct Link {
    sender: UnboundedSender<Value>,
    calls: RefCell<HashMap<u64, oneshot::Sender<Returned>>>,
    called: Cell<u64>,
    replaced: Notify,
}

/// The programs this service starts beside itself, each with its arguments.
#[derive(Default)]
pub struct Helpers {
    /// Opens the app. Without it, nothing expects an app, and the service stays until stopped.
    pub app: Vec<OsString>,
    pub tray: Vec<OsString>,
}

/// How long the service waits for someone once nobody is connected.
#[derive(Clone, Copy)]
struct Patience {
    wait: Duration,
    /// What an AI tool saved is finished first.
    finishes_jobs: bool,
}

impl Default for Patience {
    fn default() -> Self {
        Patience {
            wait: FIRST_APP,
            finishes_jobs: false,
        }
    }
}

/// An AI tool's connection. The service stays while there is one.
pub struct AgentHere(Rc<App>);

impl Drop for AgentHere {
    fn drop(&mut self) {
        let App { agents, seen, .. } = &*self.0;
        agents.set(agents.get() - 1);
        self.0.patience.set(Patience {
            wait: AGENT_LINGER,
            finishes_jobs: true,
        });
        seen.send_modify(|count| *count += 1);
    }
}

#[derive(Default)]
pub struct App {
    helpers: Helpers,
    link: RefCell<Option<Rc<Link>>>,
    agents: Cell<usize>,
    /// As the last to leave set it.
    patience: Cell<Patience>,
    /// Counts the apps and AI tools that came and went.
    seen: watch::Sender<u64>,
    /// What the user should see waits for the next app to connect.
    failures: RefCell<Vec<Value>>,
    to_open: RefCell<Option<String>>,
    /// Why the library cannot be opened, for the app to say.
    cannot_open: RefCell<Option<String>>,
    is_kept: Cell<bool>,
    tray: RefCell<Option<AbortHandle>>,
    stop: Notify,
}

impl App {
    pub fn new(helpers: Helpers) -> Rc<Self> {
        Rc::new(App {
            helpers,
            ..App::default()
        })
    }

    pub fn is_connected(&self) -> bool {
        self.link.borrow().is_some()
    }

    pub fn agent_came(self: &Rc<Self>) -> AgentHere {
        self.agents.set(self.agents.get() + 1);
        self.seen.send_modify(|count| *count += 1);
        AgentHere(self.clone())
    }

    /// Asks the connected app. Fails when there is none, or when it goes before it answers.
    pub async fn call(&self, name: &str, input: Value) -> Returned {
        let link = self.link.borrow().clone();
        let answer = link.map(|link| {
            let (sender, answer) = oneshot::channel();
            let id = link.called.get();
            link.called.set(id + 1);
            link.calls.borrow_mut().insert(id, sender);
            let mut message = json!({ "type": "call", "id": id, "name": name });
            if !input.is_null() {
                message["input"] = input;
            }
            let _ = link.sender.send(message);
            answer
        });
        match answer {
            Some(answer) => answer
                .await
                .unwrap_or_else(|_| Err("the connection closed".into())),
            None => Err("no app is connected".into()),
        }
    }

    /// Asks without waiting for the answer.
    fn tell(self: &Rc<Self>, name: &'static str, input: Value) {
        let app = self.clone();
        tokio::task::spawn_local(async move { app.call(name, input).await });
    }

    /// The connected app, started first if none is, for a question only the user can answer.
    pub async fn open(&self) -> Result<(), String> {
        if self.is_connected() {
            return Ok(());
        }
        let mut seen = self.seen.subscribe();
        let (program, arguments) = self
            .helpers
            .app
            .split_first()
            .ok_or("there is no app to open")?;
        let mut command = helper(program, arguments);
        #[cfg(unix)]
        command.process_group(0);
        let mut child = command.spawn().map_err(|error| {
            log::error("inkling could not be opened", &error);
            error.to_string()
        })?;
        // Waits for it, so it does not stay behind as a zombie.
        tokio::task::spawn_local(async move { child.wait().await });
        tokio::time::timeout(FIRST_APP, async {
            while !self.is_connected() {
                let _ = seen.changed().await;
            }
        })
        .await
        .map_err(|_| "inkling did not open".to_string())
    }

    pub fn report_failure(self: &Rc<Self>, url: &str, message: &str) {
        // Its `url` is what the user saved, so only the reason goes to the log.
        log::failed("a capture from outside the app failed", message);
        let failure = json!({ "url": url, "message": message });
        if self.is_connected() {
            self.tell("captureFailed", json!([failure]));
        } else {
            self.failures.borrow_mut().push(failure);
        }
    }

    /// Shows a capture the library already had.
    pub fn show(self: &Rc<Self>, id: &str) {
        if self.is_connected() {
            self.tell("openItem", json!(id));
        } else {
            self.to_open.replace(Some(id.to_string()));
        }
    }

    pub fn cannot_open(self: &Rc<Self>, reason: &str) {
        self.cannot_open.replace(Some(reason.to_string()));
    }

    pub fn stop(&self) {
        self.stop.notify_one();
    }

    /// Settles once the service is to stop: it was asked to, or nobody needs it any more.
    pub async fn finished(&self, library: Option<&Library>) {
        tokio::select! {
            () = self.stop.notified() => {}
            () = self.alone(library), if !self.helpers.app.is_empty() => {}
        }
        self.set_tray(None);
    }

    /// Settles once nobody is connected and the user did not ask for the service to stay.
    async fn alone(&self, library: Option<&Library>) {
        let mut seen = self.seen.subscribe();
        loop {
            seen.mark_unchanged();
            let is_kept = || self.is_kept.get() && self.cannot_open.borrow().is_none();
            let is_over = async {
                if self.is_connected() || self.agents.get() > 0 {
                    return std::future::pending().await;
                }
                let Patience {
                    wait,
                    finishes_jobs,
                } = self.patience.get();
                tokio::time::sleep(wait).await;
                if is_kept() {
                    return std::future::pending().await;
                }
                if let Some(library) = library.filter(|_| finishes_jobs) {
                    if let Err(error) = queue::idle(library).await {
                        log::failed("could not wait for jobs before stopping", &error);
                    }
                }
            };
            tokio::select! {
                _ = seen.changed() => {}
                () = is_over => return,
            }
        }
    }

    fn set_tray(&self, running: Option<AbortHandle>) {
        if let Some(tray) = self.tray.replace(running) {
            tray.abort();
        }
    }

    fn keep_running(self: &Rc<Self>, is_kept: bool) {
        self.is_kept.set(is_kept);
        if !is_kept {
            self.set_tray(None);
        } else if self.tray.borrow().is_none() && !self.helpers.tray.is_empty() {
            let app = self.clone();
            let tray = tokio::task::spawn_local(async move { app.run_tray().await });
            self.tray.replace(Some(tray.abort_handle()));
        }
    }

    /// The tray icon: a small native helper. Closing its input ends it, so it also goes if this
    /// task or the service does.
    async fn run_tray(&self) {
        let Some((program, arguments)) = self.helpers.tray.split_first() else {
            return;
        };
        for _ in 0..MOST_TRAY_STARTS {
            let mut child = match helper(program, arguments).stdin(Stdio::piped()).spawn() {
                Ok(child) => child,
                Err(error) => return log::failed("the tray helper could not start", &error),
            };
            let _input = child.stdin.take();
            match child.wait().await {
                // It exits cleanly only when the user chose Quit.
                Ok(status) if status.success() => {
                    log::info("quit from the tray", json!({}));
                    // The app stops the service once it has finished, and the wait covers one
                    // that cannot.
                    if self.call("quit", Value::Null).await.is_ok() {
                        tokio::time::sleep(QUIT).await;
                    }
                    return self.stop();
                }
                Ok(status) => {
                    log::warn("the tray helper stopped", json!({ "code": status.code() }));
                }
                Err(error) => log::failed("the tray helper stopped", &error),
            }
        }
    }

    fn adopt(self: &Rc<Self>, link: &Rc<Link>) {
        let earlier = self.link.replace(Some(link.clone()));
        if let Some(earlier) = earlier {
            earlier.replaced.notify_one();
        }
        self.seen.send_modify(|count| *count += 1);
        log::hand_over();
        let failures = self.failures.take();
        if !failures.is_empty() {
            self.tell("captureFailed", json!(failures));
        }
        if let Some(id) = self.to_open.take() {
            self.tell("openItem", json!(id));
        }
        if let Some(reason) = &*self.cannot_open.borrow() {
            self.tell("cannotOpen", json!(reason));
        }
    }
}

fn helper(program: &OsString, arguments: &[OsString]) -> tokio::process::Command {
    let mut command = background(program);
    command
        .args(arguments)
        // They are apps of their own, not more copies of what started this one.
        .env_remove("ELECTRON_RUN_AS_NODE")
        .env_remove(log::STARTED)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// Gives the log to the app while one is connected, which writes it then, and writes it here
/// when that fails. Settles once the log has ended and all of it is written.
pub async fn forward_log(app: Rc<App>, mut records: UnboundedReceiver<(String, Value)>) {
    let mut written = tokio::task::JoinSet::new();
    while let Some((source, record)) = records.recv().await {
        while written.try_join_next().is_some() {}
        let app = app.clone();
        written.spawn_local(async move {
            let input = json!({ "source": source, "record": record });
            if app.call("log", input).await.is_err() {
                log::write_here(&source, &record);
            }
        });
    }
    written.join_all().await;
}

async fn answer(
    app: &Rc<App>,
    library: Option<&Rc<Library>>,
    name: &str,
    input: Value,
) -> Returned {
    match name {
        "setKeepRunning" => app.keep_running(input == true),
        // Answered before it starts, and the app waits for its connection to close.
        "stop" => app.stop(),
        _ => {
            let library = library.ok_or("the library is not open")?;
            match name {
                "importInbox" => inbox::queue(library),
                "inboxIdle" => library.inbox.idle().await,
                "captureReceiver" => return Ok(receiver::status(library).await),
                "regeneratePairingToken" => receiver::regenerate(library).await?,
                "testReceiver" => return Ok(json!(receiver::is_answering(library).await)),
                "screenshotState" => return Ok(library.screenshots.state().await),
                "configureScreenshots" => return screenshots::configure(library, &input).await,
                _ => return Err(format!("no call named {name}")),
            }
        }
    }
    Ok(Value::Null)
}

/// Runs the app's connection until it ends.
pub async fn serve<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    app: Rc<App>,
    library: Option<Rc<Library>>,
) -> io::Result<()> {
    let (mut input, mut output) = tokio::io::split(stream);
    let (sender, mut outgoing) = unbounded_channel::<Value>();
    let link = Rc::new(Link {
        sender: sender.clone(),
        calls: RefCell::default(),
        called: Cell::default(),
        replaced: Notify::new(),
    });
    app.adopt(&link);
    if let Some(library) = &library {
        if library.models.are_here() {
            // The first search then does not wait for its model.
            let library = library.clone();
            tokio::task::spawn_local(async move { library.models.warm().await });
        } else {
            library.worker.need();
        }
    }
    let mut answering = JoinSet::new();
    let write = async {
        while let Some(message) = outgoing.recv().await {
            write_frame(&mut output, &message).await?;
        }
        Ok(())
    };
    let read = async {
        loop {
            let mut message = read_frame(&mut input, MAX_FRAME_BYTES).await?;
            let id = message["id"].take();
            if message["type"] == "call" {
                let (app, library, sender) = (app.clone(), library.clone(), sender.clone());
                answering.spawn_local(async move {
                    let given = message["input"].take();
                    let name = message["name"].as_str().unwrap_or_default();
                    let returned = match answer(&app, library.as_ref(), name, given).await {
                        Ok(value) => json!({ "type": "return", "id": id, "value": value }),
                        Err(error) => json!({ "type": "return", "id": id, "error": error }),
                    };
                    let _ = sender.send(returned);
                });
                while answering.try_join_next().is_some() {}
            } else if let Some(waiting) = id
                .as_u64()
                .and_then(|id| link.calls.borrow_mut().remove(&id))
            {
                let _ = waiting.send(match message["error"].as_str() {
                    Some(error) => Err(error.to_string()),
                    None => Ok(message["value"].take()),
                });
            }
        }
    };
    let ended = tokio::select! {
        ended = read => ended,
        ended = write => ended,
        () = link.replaced.notified() => Ok(()),
    };
    app.link.borrow_mut().take_if(|now| Rc::ptr_eq(now, &link));
    link.calls.borrow_mut().clear();
    if !app.is_connected() {
        log::take_back();
    }
    app.patience.set(Patience {
        wait: RECONNECT,
        finishes_jobs: false,
    });
    app.seen.send_modify(|count| *count += 1);
    ended
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn it_stays_while_an_ai_tool_is_connected_and_gives_the_next_one_time() {
        let app = App::new(Helpers::default());
        let soon = Patience {
            wait: Duration::ZERO,
            finishes_jobs: false,
        };
        let is_over = |after| {
            let app = app.clone();
            async move { tokio::time::timeout(after, app.alone(None)).await.is_ok() }
        };
        let (first, second) = (app.agent_came(), app.agent_came());
        drop(first);
        app.patience.set(soon);
        assert!(!is_over(Duration::from_millis(50)).await);
        drop(second);
        assert!(!is_over(Duration::from_millis(50)).await);
        app.patience.set(soon);
        assert!(is_over(Duration::from_secs(5)).await);
    }
}
