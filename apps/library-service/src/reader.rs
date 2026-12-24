//! A process that reads one file or page and leaves. What it reads may come from anyone, may take
//! hundreds of megabytes, and may never end, and none of that should be this service's to bear.
//! The two talk in lines of JSON over its input and output.

use crate::worker::background;
use serde_json::Value;
use std::ffi::OsStr;
use std::io::{BufRead, Write};
use std::process::{ExitCode, Stdio};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout};

/// Dropped, it takes its process along.
pub struct Reader {
    _process: Child,
    input: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Reader {
    /// Starts this program again, as the reader that the first argument names.
    pub fn start(arguments: &[&OsStr]) -> Result<Self, String> {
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
            _process: process,
            input,
            lines: BufReader::new(output).lines(),
        })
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
    let reading = std::thread::Builder::new().stack_size(stack).spawn(read);
    match reading.map(std::thread::JoinHandle::join) {
        Ok(Ok(Some(()))) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}
