//! The companion's own log. It is a process of its own that does not write `inkling.log`,
//! which belongs to the app or the library service. Like that one it is made to be shared: an event is fixed text,
//! and of an error only its kind and the system's number are kept, never a path or a message.

use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use time::OffsetDateTime;

const MAX_BYTES: u64 = 256 * 1024;

static LOG: OnceLock<Mutex<LogFile>> = OnceLock::new();

/// Opens the log in the library's `logs` folder. Before this, and when the folder cannot be
/// written, the lines go nowhere and the companion runs the same.
pub fn start(library_directory: &Path) {
    let _ = LOG.set(Mutex::new(LogFile::new(library_directory)));
    // A panic ends this process at once, and nothing reads its stderr.
    std::panic::set_hook(Box::new(|panic| {
        let place = panic.location().map_or(0, |location| location.line());
        write(
            "error",
            &format!("the companion crashed  line={place}"),
            None,
        );
    }));
}

pub fn info(event: &str) {
    write("info ", event, None);
}

pub fn warn(event: &str, error: Option<&io::Error>) {
    write("warn ", event, error);
}

fn write(level: &str, event: &str, error: Option<&io::Error>) {
    let Some(log) = LOG.get() else { return };
    if let Ok(mut log) = log.lock() {
        let _ = log.append(&line(OffsetDateTime::now_utc(), level, event, error));
    }
}

fn line(at: OffsetDateTime, level: &str, event: &str, error: Option<&io::Error>) -> String {
    let mut line = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}Z  {level}  {event}",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    );
    if let Some(error) = error {
        let _ = write!(line, "  error={:?}", error.kind());
        if let Some(code) = error.raw_os_error() {
            let _ = write!(line, "  code={code}");
        }
    }
    line.push('\n');
    line
}

struct LogFile {
    directory: PathBuf,
}

impl LogFile {
    fn new(library_directory: &Path) -> Self {
        Self {
            directory: library_directory.join("logs"),
        }
    }

    /// Opens the file for each line: they are few, and the app can then remove the folder.
    fn append(&mut self, line: &str) -> io::Result<()> {
        fs::create_dir_all(&self.directory)?;
        let path = self.directory.join("companion.log");
        let full = fs::metadata(&path).is_ok_and(|info| info.len() >= MAX_BYTES);
        if full {
            fs::rename(&path, self.directory.join("companion.1.log"))?;
        }
        open(&path)?.write_all(line.as_bytes())
    }
}

fn open(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_keeps_an_errors_kind_and_never_its_message() {
        let at = OffsetDateTime::from_unix_timestamp(1_797_894_878).unwrap();
        let named = io::Error::new(io::ErrorKind::NotFound, "/home/someone/private.txt");
        assert_eq!(
            line(at, "warn ", "inkling could not start", Some(&named)),
            "2026-12-21 23:14:38Z  warn   inkling could not start  error=NotFound\n"
        );
        let system = io::Error::from_raw_os_error(2);
        assert!(line(at, "warn ", "event", Some(&system)).ends_with("  error=NotFound  code=2\n"));
    }

    #[test]
    fn a_full_log_starts_over_and_keeps_one_old_file() {
        let root =
            std::env::temp_dir().join(format!("inkling-companion-log-{}", std::process::id()));
        let logs = root.join("logs");
        fs::create_dir_all(&logs).unwrap();
        fs::write(logs.join("companion.log"), vec![b'x'; MAX_BYTES as usize]).unwrap();
        LogFile::new(&root).append("newest\n").unwrap();
        assert_eq!(
            fs::read_to_string(logs.join("companion.log")).unwrap(),
            "newest\n"
        );
        assert_eq!(
            fs::metadata(logs.join("companion.1.log")).unwrap().len(),
            MAX_BYTES
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
