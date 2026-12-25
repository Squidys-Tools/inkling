//! The command's end of the library service: it connects when there is something to ask and
//! leaves again, so a tool left open never keeps the service running.

use crate::{socket, wire};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio::task::AbortHandle;

/// `ORT_DISABLE_TELEMETRY` and the rest are `WORKER_ENVIRONMENT` in the TypeScript service.
const ENVIRONMENT: [(&str, &str); 3] = [
    ("ELECTRON_RUN_AS_NODE", "1"),
    ("ORT_DISABLE_TELEMETRY", "1"),
    ("UV_THREADPOOL_SIZE", "16"),
];
const REACH: Duration = Duration::from_secs(15);
const CALL: Duration = Duration::from_secs(120);
const IDLE: Duration = Duration::from_secs(60);

const FAILED: &str = "inkling could not do that.";
const LOST: &str =
    "The connection to inkling closed. Try again, or open inkling to check the library.";

/// What `service-launch.json` says of the app, which its last service left there.
struct Launch {
    app: String,
    app_arguments: Vec<String>,
    pictures: String,
    is_packaged: bool,
}

impl Launch {
    fn read(library: &Path) -> Option<Self> {
        let bytes = std::fs::read(library.join("service-launch.json")).ok()?;
        let mut kept: Value = serde_json::from_slice(&bytes).ok()?;
        Some(Launch {
            app: kept["appExecutable"].as_str()?.to_string(),
            app_arguments: serde_json::from_value(kept["appArguments"].take()).ok()?,
            pictures: kept["picturesDirectory"].as_str()?.to_string(),
            is_packaged: kept["packaged"].as_bool()?,
        })
    }
}

/// The folder of the installed app that holds this program's own.
pub fn resources() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?.canonicalize().ok()?;
    Some(program.parent()?.parent()?.to_path_buf())
}

const fn node_platform() -> (&'static str, &'static str, &'static str) {
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    if cfg!(windows) {
        ("win32", arch, "onnxruntime.dll")
    } else if cfg!(target_os = "macos") {
        ("darwin", arch, "libonnxruntime.1.dylib")
    } else {
        ("linux", arch, "libonnxruntime.so.1")
    }
}

/// The command that runs the service this library is on: what `rustProgram` in
/// `apps/desktop/src/rust-service.ts` or `serviceArguments` in `service/launch.ts` gives the app.
fn program(library: &Path, launch: &Launch) -> Option<(PathBuf, Vec<OsString>)> {
    let resources = resources()?;
    // A development build's resources are in `.artifacts/electron-resources` of its checkout.
    let (bundled, unpacked) = if launch.is_packaged {
        (
            resources.join("app.asar"),
            // Only Electron can read inside app.asar.
            resources.join("app.asar.unpacked"),
        )
    } else {
        let checkout = resources.parent()?.parent()?.to_path_buf();
        (checkout.clone(), checkout)
    };
    let script = |name: &str| bundled.join("dist/desktop").join(name).into_os_string();
    let mut arguments: Vec<OsString> = Vec::new();
    // A build the app does not share makes it start its own service in place of this one.
    let build = format!("{}:agent", crate::VERSION);
    let mut add = |flag: &str, value: OsString| arguments.extend([flag.into(), value]);

    let executable = |name: &str| format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let rust = resources
        .join("library-service")
        .join(executable("inkling-library"));
    let app_image = std::env::var_os("APPIMAGE").filter(|path| !path.is_empty());
    let is_chosen = std::fs::read(library.join("service.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .is_some_and(|choice| choice["rust"] == true);
    let is_rust = is_chosen && app_image.is_none() && rust.is_file();

    add("--library-directory", library.into());
    add("--app-version", crate::VERSION.into());
    add("--build", build.into());
    add("--pictures-directory", launch.pictures.clone().into());
    if !is_rust {
        add("--app-executable", launch.app.clone().into());
        for argument in &launch.app_arguments {
            add("--app-argument", argument.into());
        }
        if launch.is_packaged {
            arguments.push("--packaged".into());
        }
        let (program, mut script) = match app_image {
            // An AppImage's files go when it exits, so the service is a run of its own, which
            // finds its script in its own mount.
            Some(image) => {
                let script = "import(require('node:url').pathToFileURL(require('node:path')\
                    .join(process.resourcesPath,'app.asar/dist/desktop/service.mjs')))";
                (
                    image,
                    vec![
                        "-e".into(),
                        script.into(),
                        "--".into(),
                        "--no-sandbox".into(),
                    ],
                )
            }
            None => (launch.app.clone().into(), vec![script("service.mjs")]),
        };
        script.append(&mut arguments);
        return Some((program.into(), script));
    }

    let (platform, arch, runtime) = node_platform();
    let modules = unpacked.join("node_modules");
    let models: Vec<OsString> = [
        ("--model-cache-directory", library.join("models")),
        ("--bundled-model-directory", resources.join("models")),
    ]
    .into_iter()
    .take(if launch.is_packaged { 2 } else { 1 })
    .flat_map(|(flag, path)| [flag.into(), path.into()])
    .collect();
    add(
        "--renderer-directory",
        unpacked.join("dist/renderer").into(),
    );
    add(
        "--page-reader",
        unpacked.join("dist/page-reader/page-reader.js").into(),
    );
    add(
        "--model-runtime",
        modules
            .join("onnxruntime-node/bin/napi-v6")
            .join(platform)
            .join(arch)
            .join(runtime)
            .into(),
    );
    add(
        "--text-model",
        modules
            .join("@tesseract.js-data/eng/4.0.0_best_int/eng.traineddata.gz")
            .into(),
    );
    add("--app", launch.app.clone().into());
    for argument in &launch.app_arguments {
        add("--app", argument.into());
    }
    add("--migrate", launch.app.clone().into());
    add("--migrate", script("migrate.mjs"));
    add("--worker", launch.app.clone().into());
    add("--worker", script("library-worker.mjs"));
    add("--worker", "--library-directory".into());
    add("--worker", library.into());
    for argument in &models {
        add("--worker", argument.clone());
    }
    if launch.is_packaged {
        let helper = resources
            .join("companion")
            .join(executable("inkling-companion"));
        for argument in [
            helper.into(),
            "--tray".into(),
            "--library-directory".into(),
            library.into(),
            "--inkling-executable".into(),
            launch.app.clone().into(),
        ] {
            add("--tray", argument);
        }
    }
    arguments.extend(models);
    Some((rust, arguments))
}

fn start(library: &Path) -> Result<Child, String> {
    let (program, arguments) = Launch::read(library)
        .and_then(|launch| program(library, &launch))
        .ok_or("inkling is closed and this command does not know how to start it. Open inkling once, then try again.")?;
    let mut command = Command::new(program);
    command
        .args(arguments)
        .envs(ENVIRONMENT)
        .current_dir(library)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        std::os::windows::process::CommandExt::creation_flags(
            &mut command,
            CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP,
        );
        keep_own_output();
    }
    command.spawn().map_err(|_| unreachable_library())
}

/// A program started on Windows gets every handle that can be inherited. One holding this
/// command's output would keep whoever reads it waiting until the service ends.
#[cfg(windows)]
fn keep_own_output() {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    extern "system" {
        fn SetHandleInformation(
            handle: std::os::windows::io::RawHandle,
            mask: u32,
            flags: u32,
        ) -> i32;
    }
    const HANDLE_FLAG_INHERIT: u32 = 1;
    for handle in [
        std::io::stdin().as_raw_handle(),
        std::io::stdout().as_raw_handle(),
        std::io::stderr().as_raw_handle(),
    ] {
        // SAFETY: it reads no memory of ours, and refuses a handle that is not one.
        unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
    }
}

fn unreachable_library() -> String {
    "inkling’s library could not be reached. Open inkling to see why.".into()
}

/// The calls that wait, by request. Emptied once the connection closes, which ends each of them.
type Waiting = Rc<RefCell<Option<HashMap<String, oneshot::Sender<Value>>>>>;

struct Link {
    sender: mpsc::UnboundedSender<Value>,
    waiting: Waiting,
    asked: Cell<u64>,
    running: AbortHandle,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.running.abort();
    }
}

impl Link {
    async fn dial(library: &Path) -> std::io::Result<Self> {
        let mut stream = socket::connect(library).await?;
        wire::greet(&mut stream, &wire::service_token(library)?, "agent").await?;
        let (mut input, mut output) = tokio::io::split(stream);
        let (sender, mut outgoing) = mpsc::unbounded_channel::<Value>();
        let waiting = Waiting::new(RefCell::new(Some(HashMap::new())));
        let answered = waiting.clone();
        let running = tokio::task::spawn_local(async move {
            let write = async {
                while let Some(message) = outgoing.recv().await {
                    if wire::write_frame(&mut output, &json!([0, message]))
                        .await
                        .is_err()
                    {
                        return;
                    }
                }
            };
            let read = async {
                while let Ok(mut frame) = wire::read_frame(&mut input, wire::MAX_FRAME_BYTES).await
                {
                    // The first says only that the service is ready.
                    let Some(answer) = frame.get_mut(1).map(Value::take) else {
                        continue;
                    };
                    let id = answer["requestId"].as_str().unwrap_or_default();
                    let call = answered
                        .borrow_mut()
                        .as_mut()
                        .and_then(|all| all.remove(id));
                    if let Some(call) = call {
                        let _ = call.send(answer);
                    }
                }
            };
            tokio::select! {
                () = write => {}
                () = read => {}
            }
            answered.take();
        });
        Ok(Link {
            sender,
            waiting,
            asked: Cell::new(1),
            running: running.abort_handle(),
        })
    }

    fn is_open(&self) -> bool {
        self.waiting.borrow().is_some()
    }

    /// The answer, or `None` when the connection closed before it came.
    async fn ask(&self, name: &str, payload: &Value) -> Option<Value> {
        let id = self.asked.replace(self.asked.get() + 1).to_string();
        let (sender, answer) = oneshot::channel();
        self.waiting
            .borrow_mut()
            .as_mut()?
            .insert(id.clone(), sender);
        let request = json!({
            "_tag": "Request", "id": id, "tag": name, "payload": payload, "headers": [],
        });
        self.sender.send(request).ok()?;
        answer.await.ok()
    }
}

/// Connects to the library service, starting one when none answers.
async fn reach(library: &Path) -> Result<Link, String> {
    // Checked first: making the token would also make a file in a folder given by mistake.
    if !library.join("library.sqlite3").exists() {
        return Err(format!(
            "There is no inkling library in {}. Open inkling once, or pass --library-directory.",
            library.display()
        ));
    }
    let deadline = Instant::now() + REACH;
    let mut started: Option<(Child, Instant)> = None;
    loop {
        // Whatever runs is used: only the app replaces a service of another version.
        if let Ok(link) = Link::dial(library).await {
            return Ok(link);
        }
        if Instant::now() > deadline {
            return Err(unreachable_library());
        }
        let is_starting = started.as_mut().is_some_and(|(child, at)| {
            matches!(child.try_wait(), Ok(None)) || at.elapsed() < Duration::from_millis(500)
        });
        if !is_starting {
            started = Some((start(library)?, Instant::now()));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A lazy session with one library, which closes itself when nothing uses it.
pub struct Session {
    library: PathBuf,
    link: Mutex<Option<Rc<Link>>>,
    calls: Cell<u64>,
    running: Cell<usize>,
}

/// A call being made. An AI app can cancel one, which drops it where it waits, so what ends a
/// call is in `drop`.
struct Running(Rc<Session>);

impl Running {
    fn start(session: &Rc<Session>) -> Self {
        session.running.set(session.running.get() + 1);
        Running(session.clone())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.running.set(self.0.running.get() - 1);
        self.0.calls.set(self.0.calls.get() + 1);
        self.0.leave_when_idle();
    }
}

impl Session {
    pub fn new(library: PathBuf) -> Rc<Self> {
        Rc::new(Session {
            library,
            link: Mutex::default(),
            calls: Cell::new(0),
            running: Cell::new(0),
        })
    }

    async fn attempt(&self, name: &str, payload: &Value) -> Result<Option<Value>, String> {
        let link = {
            let mut kept = self.link.lock().await;
            match kept.as_ref().filter(|link| link.is_open()) {
                Some(link) => link.clone(),
                None => kept.insert(Rc::new(reach(&self.library).await?)).clone(),
            }
        };
        tokio::time::timeout(CALL, link.ask(name, payload))
            .await
            .map_err(|_| "inkling did not answer in time.".to_string())
    }

    /// One of `AgentRpcs`, or words for the user on why it failed.
    pub async fn call(self: &Rc<Self>, name: &str, mut payload: Value) -> Result<Value, String> {
        // The contract has an option that is left out, and none that is null.
        if let Some(fields) = payload.as_object_mut() {
            fields.retain(|_, value| !value.is_null());
        }
        let running = Running::start(self);
        let mut answer = self.attempt(name, &payload).await;
        // The service may have stopped just as this arrived. A save may have been made before
        // the line dropped, so only a read is asked again.
        if matches!(answer, Ok(None)) && !name.starts_with("agentSave") {
            answer = self.attempt(name, &payload).await;
        }
        drop(running);
        let mut answer = answer?.ok_or(LOST)?;
        let exit = &mut answer["exit"];
        if exit["_tag"] == "Success" {
            return Ok(exit["value"].take());
        }
        let said = exit["cause"][0]["error"]["message"].as_str();
        Err(said.unwrap_or(FAILED).to_string())
    }

    fn leave_when_idle(self: &Rc<Self>) {
        let (session, calls) = (self.clone(), self.calls.get());
        tokio::task::spawn_local(async move {
            tokio::time::sleep(IDLE).await;
            if session.running.get() == 0 && session.calls.get() == calls {
                session.link.lock().await.take();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "current_thread")]
    async fn a_cancelled_call_does_not_keep_the_service_running() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let session = Session::new(PathBuf::new());
                // Holds the call at its first wait.
                let link = session.link.lock().await;
                let caller = session.clone();
                let call = tokio::task::spawn_local(async move {
                    caller.call("agentStatus", Value::Null).await
                });
                tokio::task::yield_now().await;
                assert_eq!(session.running.get(), 1);
                call.abort();
                assert!(call.await.unwrap_err().is_cancelled());
                assert_eq!((session.running.get(), session.calls.get()), (0, 1));
                drop(link);
            })
            .await;
    }
}
