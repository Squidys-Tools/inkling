//! A process that reads one file or page and leaves. What it reads may come from anyone, may take
//! hundreds of megabytes, and may never end, and none of that should be this service's to bear.
//! The two talk in lines of JSON over its input and output.

use crate::memory;
use serde_json::{json, Value};
use std::ffi::{OsStr, OsString};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::{ExitCode, Stdio};
use std::sync::OnceLock;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, Lines};
use tokio::process::Child;

/// The largest pictures that inkling reads take two thirds of it.
const MOST_MEMORY: isize = 3 * 1024 * 1024 * 1024;

/// The contract tests' own readers: a file with the local port they answer on, and which readers
/// they take the place of. While it is not there, no job runs.
static STAND_IN: OnceLock<PathBuf> = OnceLock::new();

pub fn stand_in_at(file: PathBuf) {
    let _ = STAND_IN.set(file);
}

fn stand_in(name: &str) -> Option<u16> {
    let written = std::fs::read(STAND_IN.get()?).ok()?;
    let written: Value = serde_json::from_slice(&written).ok()?;
    let is_named = written["readers"].as_array()?.contains(&json!(name));
    is_named.then(|| written["port"].as_u64()?.try_into().ok())?
}

pub fn is_stood_in(name: &str) -> bool {
    stand_in(name).is_some()
}

pub fn is_held() -> bool {
    STAND_IN.get().is_some_and(|file| !file.exists())
}

/// Settles once jobs may run, which is at once outside the contract tests.
pub async fn ready() {
    while is_held() {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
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

/// Dropped, it takes its process along.
pub struct Reader {
    process: Option<Child>,
    input: Box<dyn AsyncWrite + Unpin>,
    lines: Lines<BufReader<Box<dyn AsyncRead + Unpin>>>,
}

impl Reader {
    /// Starts this program again, as the reader that the first argument names.
    pub fn start(arguments: &[&OsStr]) -> Result<Self, String> {
        if let Some(port) = arguments.first().and_then(|name| stand_in(name.to_str()?)) {
            return Self::connect(port, arguments[0]).map_err(|error| error.to_string());
        }
        let this = std::env::current_exe().map_err(|error| error.to_string())?;
        let mut process = background(&this.into())
            .args(arguments)
            // ONNX Runtime reads it as it loads.
            .env("ORT_DISABLE_TELEMETRY", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| error.to_string())?;
        let input = process.stdin.take().ok_or("a reader has no input")?;
        let output = process.stdout.take().ok_or("a reader has no output")?;
        Ok(Self {
            process: Some(process),
            input: Box::new(input),
            lines: BufReader::new(Box::new(output) as _).lines(),
        })
    }

    fn connect(port: u16, name: &OsStr) -> std::io::Result<Self> {
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port))?;
        stream.set_nodelay(true)?;
        stream.write_all(format!("{}\n", json!({ "reader": name.to_str() })).as_bytes())?;
        stream.set_nonblocking(true)?;
        let (output, input) = tokio::net::TcpStream::from_std(stream)?.into_split();
        Ok(Self {
            process: None,
            input: Box::new(input),
            lines: BufReader::new(Box::new(output) as _).lines(),
        })
    }

    /// Whether it can be kept for another request. A test's own readers come and go.
    pub fn can_stay(&self) -> bool {
        self.process.is_some()
    }

    pub async fn say(&mut self, message: &Value) -> Result<(), String> {
        let line = format!("{message}\n");
        let said = self.input.write_all(line.as_bytes()).await;
        said.map_err(|error| error.to_string())
    }

    pub async fn hear(&mut self) -> Result<Value, String> {
        let line = self.lines.next_line().await;
        let line = line.map_err(|error| error.to_string())?;
        let line = line.ok_or("the reader stopped")?;
        serde_json::from_str(&line).map_err(|error| error.to_string())
    }
}

/// The reader's own side: the next line, or `None` once the service is gone.
pub fn hear() -> Option<Value> {
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).ok()?;
    serde_json::from_str(&line).ok()
}

pub fn say(message: &Value) -> Option<()> {
    let mut output = std::io::stdout().lock();
    writeln!(output, "{message}").ok()?;
    output.flush().ok()
}

/// Runs a reader with a stack for files that nest deeply, each level being a call.
pub fn run(stack: usize, read: impl FnOnce() -> Option<()> + Send + 'static) -> ExitCode {
    memory::limit(MOST_MEMORY);
    let reading = std::thread::Builder::new().stack_size(stack).spawn(read);
    match reading.map(std::thread::JoinHandle::join) {
        Ok(Ok(Some(()))) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}
