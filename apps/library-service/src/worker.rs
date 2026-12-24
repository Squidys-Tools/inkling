//! The model worker: a process that recognizes text, embeds, draws thumbnails and fetches
//! pages. It connects to the library's socket and then answers calls, so here the library is
//! the client of `WorkerRpcs` in `packages/contracts/src/jobs.ts`.

use crate::database::Library;
use crate::log;
use crate::wire::{read_frame, write_frame, MAX_FRAME_BYTES};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::OsString;
use std::io;
use std::process::Stdio;
use std::rc::Rc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, BufReader};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::sync::Notify;

/// Why a job did not finish.
#[derive(Debug)]
pub enum Stopped {
    /// It could not run yet, and goes back to the queue without spending a retry.
    Postponed,
    Failed {
        reason: String,
        /// Trying again would fail the same way.
        permanent: bool,
    },
}

impl From<String> for Stopped {
    fn from(reason: String) -> Self {
        Stopped::Failed {
            reason,
            permanent: false,
        }
    }
}

struct Link {
    sender: UnboundedSender<Value>,
    /// Calls waiting on an answer. Dropping them tells each that the worker is gone.
    calls: RefCell<HashMap<String, UnboundedSender<Value>>>,
    called: Cell<u64>,
}

#[derive(Default)]
pub struct Worker {
    link: RefCell<Option<Rc<Link>>>,
    arrived: Notify,
    /// When this worker last did anything for the library, if it has.
    used: Cell<Option<Instant>>,
    recycled: Notify,
}

/// One call to the worker. Dropped before its end, it is called off there too.
pub struct Call {
    link: Rc<Link>,
    id: String,
    answers: UnboundedReceiver<Value>,
    ended: bool,
}

impl Worker {
    pub fn is_connected(&self) -> bool {
        self.link.borrow().is_some()
    }

    pub async fn connected(&self) {
        while self.link.borrow().is_none() {
            self.arrived.notified().await;
        }
        // Every lane waits here, and each wake is one lane's.
        self.arrived.notify_one();
    }

    pub fn call(&self, tag: &str, payload: Value) -> Result<Call, Stopped> {
        let link = self.link.borrow().clone().ok_or(Stopped::Postponed)?;
        self.used.set(Some(Instant::now()));
        link.called.set(link.called.get() + 1);
        let id = link.called.get().to_string();
        let (sender, answers) = unbounded_channel();
        link.calls.borrow_mut().insert(id.clone(), sender);
        let _ = link.sender.send(json!({
            "_tag": "Request", "id": id, "tag": tag, "payload": payload, "headers": [],
        }));
        Ok(Call {
            link,
            id,
            answers,
            ended: false,
        })
    }

    pub async fn ask(&self, tag: &str, payload: Value) -> Result<Value, Stopped> {
        let mut call = self.call(tag, payload)?;
        loop {
            if let Answer::End(value) = call.next().await? {
                return Ok(value);
            }
        }
    }
}

pub enum Answer {
    Events(Vec<Value>),
    End(Value),
}

impl Call {
    pub async fn next(&mut self) -> Result<Answer, Stopped> {
        let Some(mut answer) = self.answers.recv().await else {
            self.ended = true;
            // The job may be what stopped it, so this spends a retry.
            return Err("the worker process stopped".to_string().into());
        };
        if answer["_tag"] == "Chunk" {
            // The worker sends the next only once it hears this one arrived.
            let _ = self
                .link
                .sender
                .send(json!({ "_tag": "Ack", "requestId": self.id }));
            let events = answer["values"].as_array_mut().map(std::mem::take);
            return Ok(Answer::Events(events.unwrap_or_default()));
        }
        self.ended = true;
        let exit = &mut answer["exit"];
        if exit["_tag"] == "Success" {
            return Ok(Answer::End(exit["value"].take()));
        }
        let cause = exit["cause"].as_array().map_or(&[][..], Vec::as_slice);
        let failed = cause.iter().find(|reason| reason["_tag"] == "Fail");
        let died = cause.iter().find(|reason| reason["_tag"] == "Die");
        Err(match (failed, died) {
            (Some(failed), _) => Stopped::Failed {
                reason: message(&failed["error"]),
                permanent: failed["error"]["permanent"] == true,
            },
            (None, Some(died)) => message(&died["defect"]).into(),
            // Called off by a worker that is shutting down.
            (None, None) => Stopped::Postponed,
        })
    }
}

fn message(error: &Value) -> String {
    error["message"]
        .as_str()
        .or(error.as_str())
        .unwrap_or("the worker failed")
        .to_string()
}

impl Drop for Call {
    fn drop(&mut self) {
        self.link.calls.borrow_mut().remove(&self.id);
        if !self.ended {
            let _ = self
                .link
                .sender
                .send(json!({ "_tag": "Interrupt", "requestId": self.id }));
        }
    }
}

/// Runs a worker's connection until it ends. The newest worker takes the calls.
pub async fn serve<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    worker: &Worker,
) -> io::Result<()> {
    let (mut input, mut output) = tokio::io::split(stream);
    if read_frame(&mut input, MAX_FRAME_BYTES).await? != json!([0]) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let (sender, mut outgoing) = unbounded_channel();
    let link = Rc::new(Link {
        sender,
        calls: RefCell::default(),
        called: Cell::default(),
    });
    worker.link.replace(Some(link.clone()));
    worker.arrived.notify_one();
    let write = async {
        while let Some(message) = outgoing.recv().await {
            write_frame(&mut output, &json!([0, message])).await?;
        }
        Ok(())
    };
    let read = async {
        loop {
            let mut envelope = read_frame(&mut input, MAX_FRAME_BYTES).await?;
            let message = envelope[1].take();
            let id = match &message["requestId"] {
                Value::String(id) => id.clone(),
                other => other.to_string(),
            };
            match message["_tag"].as_str() {
                Some("Chunk" | "Exit") => {
                    worker.used.set(Some(Instant::now()));
                    if let Some(call) = link.calls.borrow().get(&id) {
                        let _ = call.send(message);
                    }
                }
                Some("Pong") => {}
                // A protocol error fails every call, as the connection closing does.
                _ => return Err(io::ErrorKind::InvalidData.into()),
            }
        }
    };
    let ended = tokio::select! {
        ended = read => ended,
        ended = write => ended,
    };
    worker
        .link
        .borrow_mut()
        .take_if(|now| Rc::ptr_eq(now, &link));
    link.calls.borrow_mut().clear();
    ended
}

/// A program that opens no console window of its own on Windows.
pub fn background(program: &OsString) -> tokio::process::Command {
    #[allow(unused_mut)]
    let mut command = tokio::process::Command::new(program);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

const RESTART_WINDOW: Duration = Duration::from_secs(60);
const MOST_RESTARTS: usize = 3;

/// Runs the worker process, and starts it again when it stops, until it has stopped more than
/// three times in a minute. It leaves by itself once this service's end of the socket closes.
pub async fn keep_running(library: Rc<Library>, command: Vec<OsString>) {
    let mut stops: Vec<Instant> = Vec::new();
    loop {
        let started = background(&command[0])
            .args(&command[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn();
        match started {
            Ok(mut child) => {
                let printed = child.stderr.take();
                tokio::task::spawn_local(async move {
                    let mut lines = BufReader::new(printed?).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        log::write_line("worker", &line);
                    }
                    Some(())
                });
                tokio::select! {
                    ended = child.wait() => {
                        let code = ended.ok().and_then(|status| status.code());
                        log::warn("worker process stopped", json!({ "code": code }));
                    }
                    () = library.worker.recycled.notified() => {
                        let _ = child.kill().await;
                        continue;
                    }
                }
            }
            Err(error) => log::failed("the worker could not start", &error),
        }
        stops.retain(|stop| stop.elapsed() < RESTART_WINDOW);
        stops.push(Instant::now());
        if stops.len() > MOST_RESTARTS {
            log::warn(
                "the worker keeps stopping; background jobs wait until inkling starts again",
                json!({}),
            );
            return;
        }
    }
}

const IDLE: Duration = Duration::from_secs(60);
const IDLE_CHECK: Duration = Duration::from_secs(15);

/// Replaces the worker once it has sat idle with no app open. A worker holds the models it
/// loaded, several times what a fresh one does, and nothing is waiting on it then.
pub async fn recycle_when_idle(library: Rc<Library>) {
    let worker = &library.worker;
    let is_settled = || {
        !library.app.is_connected() && worker.used.get().is_some_and(|used| used.elapsed() >= IDLE)
    };
    loop {
        tokio::time::sleep(IDLE_CHECK).await;
        if !is_settled() {
            continue;
        }
        let used = worker.used.get();
        // A long job makes no calls while it runs, so the queue is asked too.
        let is_idle = crate::queue::idle(&library).await.is_ok();
        if is_idle && worker.used.get() == used && is_settled() {
            log::info("restarting the idle worker to free its memory", json!({}));
            worker.used.take();
            worker.recycled.notify_waiters();
        }
    }
}
