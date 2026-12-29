use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;
use std::sync::Mutex;

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::writer::MakeWriterExt as _;

/// The log the desktop app appends to, inside the library's log folder.
pub const LOG_FILE: &str = "inkling.log";
/// The log before this one, kept when the current one grows past [`LOG_LIMIT`].
const OLD_LOG_FILE: &str = "inkling.log.1";
const LOG_LIMIT: u64 = 5 * 1024 * 1024;

fn filter() -> EnvFilter {
    EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,inkling=debug"))
}

/// Initializes structured tracing once for a service or CLI process.
pub fn init_tracing(json: bool) {
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter())
        .with_target(true);
    if json {
        let _ = builder.json().try_init();
    } else {
        let _ = builder.compact().try_init();
    }
}

/// Initializes tracing to standard error and to [`LOG_FILE`] in `dir`, crashes included. A
/// windowed app has nowhere to show standard error, so the file is what a person can send.
pub fn init_file_tracing(dir: &Path) {
    let file = match open_log(dir) {
        Ok(file) => file,
        Err(error) => {
            init_tracing(false);
            tracing::warn!("no log file is being written: {error}");
            return;
        }
    };
    let initialized = tracing_subscriber::fmt()
        .with_env_filter(filter())
        .with_target(true)
        .with_ansi(false)
        .with_writer(Mutex::new(file).and(io::stderr))
        .compact()
        .try_init();
    if initialized.is_ok() {
        let report = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            tracing::error!("{panic}");
            report(panic);
        }));
    }
}

fn open_log(dir: &Path) -> io::Result<File> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(LOG_FILE);
    if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > LOG_LIMIT) {
        std::fs::rename(&path, dir.join(OLD_LOG_FILE))?;
    }
    OpenOptions::new().create(true).append(true).open(path)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    #[test]
    fn a_log_is_added_to_until_it_grows_too_large() {
        let dir = tempfile::tempdir().expect("tempdir");
        let logs = dir.path().join("logs");
        writeln!(open_log(&logs).expect("new log"), "first").expect("write");
        writeln!(open_log(&logs).expect("same log"), "second").expect("write");
        let read = |name| std::fs::read_to_string(logs.join(name)).expect("read");
        assert_eq!(read(LOG_FILE), "first\nsecond\n");

        let full = open_log(&logs).expect("log");
        full.set_len(LOG_LIMIT + 1).expect("grow");
        drop(full);
        writeln!(open_log(&logs).expect("fresh log"), "third").expect("write");
        assert_eq!(read(LOG_FILE), "third\n");
        assert!(logs.join(OLD_LOG_FILE).exists());
    }
}
