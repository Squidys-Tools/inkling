//! The inbox folder, where another program leaves captures for inkling to take in whether or not
//! it is running: `apps/desktop/src/capture/inbox.ts`. A file that cannot be a capture moves to
//! `rejected`, and one that cannot be saved yet stays for another try.

use crate::capture::{self, Capture, Saved, MAX_JSON_BYTES};
use crate::database::Library;
use crate::log;
use crate::text::trim;
use chrono::DateTime;
use regex::Regex;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};
use tokio::sync::Notify;
use tokio::task::AbortHandle;

const REJECTED_RETENTION: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const RETRY: Duration = Duration::from_secs(10);
const SAVE_RETRY_DELAYS: [u64; 2] = [100, 300];

#[derive(Default)]
pub struct Inbox {
    is_importing: Cell<bool>,
    is_asked_again: Cell<bool>,
    retry: RefCell<Option<AbortHandle>>,
    settled: Notify,
    /// What the last pass found, so the same is logged once.
    last: RefCell<Summary>,
}

#[derive(Clone, Default, PartialEq)]
struct Summary {
    imported: u32,
    existing: u32,
    rejected: u32,
    retained: u32,
    purged_rejected: u32,
}

impl Inbox {
    /// Settles when no pass is running and none is to be tried again.
    pub async fn idle(&self) {
        loop {
            let settled = self.settled.notified();
            if !self.is_importing.get() && self.retry.borrow().is_none() {
                return;
            }
            settled.await;
        }
    }

    /// Lets a pass that is running finish, and tries none again.
    pub async fn close(&self) {
        if let Some(retry) = self.retry.take() {
            retry.abort();
        }
        while self.is_importing.get() {
            self.settled.notified().await;
        }
        if let Some(retry) = self.retry.take() {
            retry.abort();
        }
    }
}

/// Reads the inbox, again if it is being read: a file can arrive after the folder was listed.
pub fn queue(library: &Rc<Library>) {
    let inbox = &library.inbox;
    if let Some(retry) = inbox.retry.take() {
        retry.abort();
    }
    if inbox.is_importing.replace(true) {
        inbox.is_asked_again.set(true);
        return;
    }
    let library = library.clone();
    tokio::task::spawn_local(async move {
        let inbox = &library.inbox;
        let summary = loop {
            inbox.is_asked_again.set(false);
            let summary = import(&library).await;
            // A retry every ten seconds finds the same files; only the first says so.
            if inbox.last.replace(summary.clone()) != summary && summary != Summary::default() {
                let found = json!({
                    "imported": summary.imported,
                    "existing": summary.existing,
                    "rejected": summary.rejected,
                    "retained": summary.retained,
                    "purgedRejected": summary.purged_rejected,
                });
                let say = if summary.retained > 0 {
                    log::warn
                } else {
                    log::info
                };
                say("capture inbox read", found);
            }
            if !inbox.is_asked_again.get() {
                break summary;
            }
        };
        if summary.retained > 0 {
            let again = library.clone();
            let retry = tokio::task::spawn_local(async move {
                tokio::time::sleep(RETRY).await;
                again.inbox.retry.take();
                queue(&again);
            });
            inbox.retry.replace(Some(retry.abort_handle()));
        }
        inbox.is_importing.set(false);
        inbox.settled.notify_waiters();
    });
}

/// The named file and never what a link points to.
pub fn open_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        // Without waiting, for a pipe that took the file's place and has nobody writing to it.
        let flags = libc::O_NOFOLLOW | libc::O_NONBLOCK;
        std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, flags);
    }
    #[cfg(windows)]
    {
        // Opens the link itself, which its metadata then says it is.
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        std::os::windows::fs::OpenOptionsExt::custom_flags(
            &mut options,
            FILE_FLAG_OPEN_REPARSE_POINT,
        );
    }
    options.open(path)
}

fn is_missing(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound
}

enum Found {
    Missing,
    Retry,
    Invalid(&'static str),
    File(Vec<u8>),
}

fn read_file(path: &Path) -> Found {
    let or_later = |error: io::Error| {
        if is_missing(&error) {
            Found::Missing
        } else {
            Found::Retry
        }
    };
    let before = match fs::symlink_metadata(path) {
        Ok(before) => before,
        Err(error) => return or_later(error),
    };
    if before.is_symlink() {
        return Found::Invalid("The inbox capture is a link, not a file.");
    }
    if !before.is_file() {
        return Found::Invalid("The inbox capture is not a regular file.");
    }
    let file = match open_file(path) {
        Ok(file) => file,
        Err(error) => return or_later(error),
    };
    let Ok(opened) = file.metadata() else {
        return Found::Retry;
    };
    if !opened.is_file() {
        return Found::Invalid("The inbox capture is not a regular file.");
    }
    if opened.len() > MAX_JSON_BYTES as u64 {
        return Found::Invalid("The inbox capture exceeds the capture size limit.");
    }
    let mut bytes = Vec::new();
    match file.take(opened.len() + 1).read_to_end(&mut bytes) {
        // Still being written.
        Ok(length) if length as u64 == opened.len() => Found::File(bytes),
        _ => Found::Retry,
    }
}

/// Reads the envelope, then its payload as strictly as a request from the browser extension.
fn read_capture(bytes: &[u8]) -> Result<(Capture, String), String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "the inbox file is not valid UTF-8")?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let intent: Value = serde_json::from_str(text).unwrap_or_default();
    let (Some(version), Some(received), Some(source), Some(payload)) = (
        intent["version"]
            .as_f64()
            .filter(|version| version.fract() == 0.0),
        intent["receivedAt"].as_str(),
        intent["source"].as_str(),
        intent.get("payload"),
    ) else {
        return Err("the inbox file is not a JSON capture intent".into());
    };
    if (version - 1.0).abs() > 0.0 {
        return Err("unsupported inbox capture version".into());
    }
    if DateTime::parse_from_rfc3339(received).is_err()
        && received.parse::<chrono::NaiveDate>().is_err()
        && DateTime::parse_from_rfc2822(received).is_err()
    {
        return Err("the inbox capture has an invalid receivedAt time".into());
    }
    let source = trim(source);
    if source.is_empty() {
        return Err("the inbox capture does not name its source".into());
    }
    Ok((capture::read(payload)?, source.to_string()))
}

#[derive(PartialEq)]
enum Folder {
    Missing,
    Available,
    Unavailable,
}

/// A folder is usable only as a real one inside its parent, never as a link out of the library.
fn folder(path: &Path, parent: &Path) -> Folder {
    match fs::symlink_metadata(path) {
        Err(error) if is_missing(&error) => return Folder::Missing,
        Ok(found) if found.is_dir() && !found.is_symlink() => {}
        _ => return Folder::Unavailable,
    }
    match (fs::canonicalize(path), fs::canonicalize(parent)) {
        (Ok(path), Ok(parent)) if path.starts_with(&parent) => Folder::Available,
        _ => Folder::Unavailable,
    }
}

struct Paths {
    library: PathBuf,
    inbox: PathBuf,
    rejected: PathBuf,
}

impl Paths {
    fn is_usable(&self) -> bool {
        folder(&self.inbox, &self.library) == Folder::Available
    }

    fn is_rejected_usable(&self) -> bool {
        folder(&self.rejected, &self.inbox) == Folder::Available
    }

    /// Moves a file out of the way. One that cannot be moved is still in the inbox, and saying so
    /// now would repeat on every pass.
    fn reject(&self, name: &str) -> bool {
        if !self.is_usable() {
            return false;
        }
        // Only a missing folder is made: a link or plain file there is never opened as a way out.
        if folder(&self.rejected, &self.inbox) == Folder::Missing {
            let _ = fs::create_dir(&self.rejected);
        }
        let to = self.rejected.join(name);
        if !self.is_rejected_usable() || fs::rename(self.inbox.join(name), &to).is_err() {
            return false;
        }
        // It is kept from when it was turned away, not from when it was written.
        let mut options = OpenOptions::new();
        options.write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW);
        if fs::symlink_metadata(&to).is_ok_and(|found| found.is_file()) {
            let _ = options
                .open(&to)
                .and_then(|file| file.set_modified(SystemTime::now()));
        }
        true
    }

    fn purge_rejected(&self) -> u32 {
        let mut purged = 0;
        for name in capture_files(&self.rejected).unwrap_or_default() {
            let path = self.rejected.join(name);
            let is_old = fs::symlink_metadata(&path).is_ok_and(|found| {
                !found.is_dir()
                    && found
                        .modified()
                        .is_ok_and(|at| at.elapsed().is_ok_and(|age| age >= REJECTED_RETENTION))
            });
            // Checked again for each, since the folder could be swapped for a link meanwhile.
            if is_old && self.is_rejected_usable() && fs::remove_file(path).is_ok() {
                purged += 1;
            }
        }
        purged
    }
}

/// The captures in a folder, in order: files named by a hash.
fn capture_files(folder: &Path) -> io::Result<Vec<String>> {
    static NAME: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[0-9a-f]{64}\.json$").expect("a valid pattern"));
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)? {
        if let Ok(name) = entry?.file_name().into_string() {
            if NAME.is_match(&name) {
                names.push(name);
            }
        }
    }
    names.sort_unstable();
    Ok(names)
}

async fn import(library: &Rc<Library>) -> Summary {
    let mut summary = Summary::default();
    let root = library.database_path.with_file_name("");
    let inbox = root.join("inbox");
    let paths = Paths {
        library: root,
        rejected: inbox.join("rejected"),
        inbox,
    };
    if folder(&paths.inbox, &paths.library) == Folder::Missing {
        return summary;
    }
    let names = if paths.is_usable() {
        summary.purged_rejected = paths.purge_rejected();
        capture_files(&paths.inbox)
    } else {
        Err(io::ErrorKind::NotADirectory.into())
    };
    let Ok(names) = names else {
        // The shape is wrong now, but a folder being swapped in is there soon.
        summary.retained = 1;
        return summary;
    };
    for name in names {
        match import_file(library, &paths, &name).await {
            Outcome::Saved(saved) if saved.is_existing => {
                library.app.show(&saved.id);
                summary.existing += 1;
            }
            Outcome::Saved(_) => summary.imported += 1,
            Outcome::Retained => summary.retained += 1,
            Outcome::Gone => {}
            Outcome::Rejected { message, url } => {
                if paths.reject(&name) {
                    library
                        .app
                        .report_failure(url.as_deref().unwrap_or(&name), &message);
                    summary.rejected += 1;
                } else {
                    summary.retained += 1;
                }
            }
        }
    }
    summary
}

enum Outcome {
    Saved(Saved),
    Retained,
    Gone,
    Rejected {
        message: String,
        url: Option<String>,
    },
}

async fn import_file(library: &Rc<Library>, paths: &Paths, name: &str) -> Outcome {
    if !paths.is_usable() {
        return Outcome::Retained;
    }
    let path = paths.inbox.join(name);
    let reject = |message: String, url: Option<&str>| Outcome::Rejected {
        message,
        url: url.map(str::to_string),
    };
    let bytes = match read_file(&path) {
        Found::Missing => return Outcome::Gone,
        Found::Retry => return Outcome::Retained,
        Found::Invalid(message) => return reject(message.to_string(), None),
        Found::File(bytes) => bytes,
    };
    let (capture, source) = match read_capture(&bytes) {
        Ok(read) => read,
        Err(reason) => return reject(format!("The inbox capture is invalid: {reason}"), None),
    };
    let saved = match save_with_retries(library, &capture, &source).await {
        Ok(Some(saved)) => saved,
        // The library is busy: the file stays for the next pass.
        Ok(None) => return Outcome::Retained,
        Err(reason) => {
            let message = format!("The inbox capture could not be saved: {reason}");
            return reject(message, capture.page());
        }
    };
    // If the service stops here, the next pass finds the same content already saved and comes to
    // the same delete. Only after the delete is the import done.
    if !paths.is_usable() || fs::remove_file(&path).is_err_and(|error| !is_missing(&error)) {
        return Outcome::Retained;
    }
    Outcome::Saved(saved)
}

async fn save_with_retries(
    library: &Rc<Library>,
    capture: &Capture,
    source: &str,
) -> Result<Option<Saved>, String> {
    static PASSING: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new("(?i)busy|locked|unavailable|timed? ?out|closed|disconnected")
            .expect("a valid pattern")
    });
    let mut delays = SAVE_RETRY_DELAYS.iter();
    loop {
        let failure = match capture::save(library, capture, source).await {
            Ok(saved) => return Ok(Some(saved)),
            Err(failure) => failure,
        };
        if PASSING.is_match(&failure.message) {
            return Ok(None);
        }
        let Some(delay) = delays.next() else {
            return Err(failure.message.into_owned());
        };
        tokio::time::sleep(Duration::from_millis(*delay)).await;
    }
}
