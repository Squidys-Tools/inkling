//! What a connected browser extension may do, and how it gets connected.
//!
//! The extension holds its own token. It saves through `CaptureService` and does nothing
//! else: the window's token, which reads and changes the whole library, never leaves the app.
//! The extension is handed its token only after the person allows it in the app.

use inkling_core::random_alphanumeric_token;
use inkling_protocol::constant_time_eq;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::watch;

const TOKEN_FILE: &str = "extension_token";
const TOKEN_LEN: usize = 64;
/// The extension asks for the answer every second. A request nobody has asked about for this
/// long was abandoned, so a new one replaces it instead of cancelling both.
const ABANDONED_AFTER: Duration = Duration::from_secs(10);

/// The answer to a request to connect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairingAnswer {
    Pending,
    Approved(String),
    Denied,
    /// No such request: it was answered and read, replaced, or never made.
    Expired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decision {
    Pending,
    Approved,
    Denied,
}

#[derive(Debug)]
struct Request {
    id: String,
    decision: Decision,
    last_polled: Instant,
}

#[derive(Debug, Default)]
struct State {
    token: Option<String>,
    request: Option<Request>,
}

#[derive(Debug)]
pub struct ExtensionAccess {
    token_path: PathBuf,
    state: Mutex<State>,
    pending: watch::Sender<Option<String>>,
}

fn token_looks_valid(token: &str) -> bool {
    (32..=128).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Writes the token where only this user can read it, never leaving half a file.
fn persist(path: &Path, token: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let _ = fs::remove_file(&temporary);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let outcome = (|| -> io::Result<()> {
        let mut file = options.open(&temporary)?;
        file.write_all(token.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if outcome.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    outcome
}

fn new_secret(len: usize) -> io::Result<String> {
    random_alphanumeric_token(len).map_err(|err| io::Error::other(err.to_string()))
}

impl ExtensionAccess {
    #[must_use]
    pub fn open(library_root: &Path) -> Self {
        let token_path = library_root.join(TOKEN_FILE);
        let token = fs::read_to_string(&token_path)
            .ok()
            .map(|stored| stored.trim().to_owned())
            .filter(|stored| token_looks_valid(stored));
        Self {
            token_path,
            state: Mutex::new(State {
                token,
                request: None,
            }),
            pending: watch::Sender::new(None),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether `candidate` is the token a connected browser holds.
    #[must_use]
    pub fn verify(&self, candidate: &str) -> bool {
        self.state()
            .token
            .as_deref()
            .is_some_and(|token| constant_time_eq(candidate, token))
    }

    /// Whether any browser has been allowed to save here.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.state().token.is_some()
    }

    /// Drops a request the extension has stopped asking about, so the app stops asking too.
    pub fn expire_abandoned(&self) {
        let expired = {
            let mut state = self.state();
            if state.request.as_ref().is_some_and(|request| {
                request.decision == Decision::Pending
                    && request.last_polled.elapsed() >= ABANDONED_AFTER
            }) {
                state.request = None;
                true
            } else {
                false
            }
        };
        if expired {
            self.pending.send_replace(None);
        }
    }

    /// The id of the request waiting for the person, and each change to it.
    #[must_use]
    pub fn watch_pending(&self) -> watch::Receiver<Option<String>> {
        self.pending.subscribe()
    }

    /// Asks the person to allow a browser. One request waits at a time: a second one while they
    /// are deciding cancels both, so another extension cannot slip its own request under their
    /// click. Returns the secret that reads the answer, or `None` when both were cancelled.
    ///
    /// # Errors
    /// Returns an error when the system has no randomness to give.
    pub fn request(&self) -> io::Result<Option<String>> {
        let pending_next = {
            let mut state = self.state();
            if let Some(current) = state.request.as_mut()
                && current.decision == Decision::Pending
                && current.last_polled.elapsed() < ABANDONED_AFTER
            {
                current.decision = Decision::Denied;
                None
            } else {
                let id = new_secret(32)?;
                state.request = Some(Request {
                    id: id.clone(),
                    decision: Decision::Pending,
                    last_polled: Instant::now(),
                });
                Some(id)
            }
        };
        self.pending.send_replace(pending_next.clone());
        Ok(pending_next)
    }

    /// The answer to request `id`. An approval hands the token over a single time.
    pub fn poll(&self, id: &str) -> PairingAnswer {
        let mut state = self.state();
        let Some(request) = state
            .request
            .as_mut()
            .filter(|r| constant_time_eq(&r.id, id))
        else {
            return PairingAnswer::Expired;
        };
        request.last_polled = Instant::now();
        let decision = request.decision;
        if decision == Decision::Pending {
            return PairingAnswer::Pending;
        }
        state.request = None;
        match (decision, &state.token) {
            (Decision::Approved, Some(token)) => PairingAnswer::Approved(token.clone()),
            _ => PairingAnswer::Denied,
        }
    }

    /// The person's answer. Returns `false` when `id` is no longer waiting.
    ///
    /// # Errors
    /// Returns an error when the token cannot be saved; the request keeps waiting.
    pub fn answer(&self, id: &str, allow: bool) -> io::Result<bool> {
        let answered = {
            let mut state = self.state();
            let waiting = state
                .request
                .as_ref()
                .is_some_and(|r| constant_time_eq(&r.id, id) && r.decision == Decision::Pending);
            if !waiting {
                return Ok(false);
            }
            // Browsers already connected keep the same token.
            if allow && state.token.is_none() {
                let token = new_secret(TOKEN_LEN)?;
                persist(&self.token_path, &token)?;
                state.token = Some(token);
            }
            if let Some(request) = state.request.as_mut() {
                request.decision = if allow {
                    Decision::Approved
                } else {
                    Decision::Denied
                };
            }
            true
        };
        self.pending.send_replace(None);
        Ok(answered)
    }

    /// Forgets the token, so every browser has to be allowed again.
    ///
    /// # Errors
    /// Returns an error when the saved token cannot be removed; browsers stay connected.
    pub fn disconnect_all(&self) -> io::Result<()> {
        {
            let mut state = self.state();
            match fs::remove_file(&self.token_path) {
                Ok(()) => {}
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => return Err(err),
            }
            state.token = None;
            state.request = None;
        }
        self.pending.send_replace(None);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn approved_token(access: &ExtensionAccess) -> String {
        let id = access.request().expect("random").expect("request");
        assert!(access.answer(&id, true).expect("save"));
        match access.poll(&id) {
            PairingAnswer::Approved(token) => token,
            other => panic!("expected approval, got {other:?}"),
        }
    }

    #[test]
    fn hands_the_token_over_once_and_only_after_approval() {
        let dir = tempdir().expect("tempdir");
        let access = ExtensionAccess::open(dir.path());
        assert!(!access.verify(""));
        assert!(!dir.path().join(TOKEN_FILE).exists());

        let id = access.request().expect("random").expect("request");
        assert_eq!(access.watch_pending().borrow().as_deref(), Some(&*id));
        assert_eq!(access.poll(&id), PairingAnswer::Pending);
        assert_eq!(access.poll("guess"), PairingAnswer::Expired);
        assert!(!access.answer("guess", true).expect("ignored"));
        assert!(access.answer(&id, true).expect("save"));
        let PairingAnswer::Approved(token) = access.poll(&id) else {
            panic!("expected approval");
        };
        assert!(token_looks_valid(&token));
        assert!(access.verify(&token));
        assert_eq!(access.poll(&id), PairingAnswer::Expired);
        assert_eq!(*access.watch_pending().borrow(), None);
    }

    #[test]
    fn a_refused_browser_gets_nothing() {
        let dir = tempdir().expect("tempdir");
        let access = ExtensionAccess::open(dir.path());
        let id = access.request().expect("random").expect("request");
        assert!(access.answer(&id, false).expect("answer"));
        assert_eq!(access.poll(&id), PairingAnswer::Denied);
        assert!(!dir.path().join(TOKEN_FILE).exists());
    }

    #[test]
    fn a_second_request_during_a_decision_cancels_both() {
        let dir = tempdir().expect("tempdir");
        let access = ExtensionAccess::open(dir.path());
        let first = access.request().expect("random").expect("request");
        assert_eq!(access.request().expect("random"), None);
        assert!(!access.answer(&first, true).expect("too late"));
        assert_eq!(access.poll(&first), PairingAnswer::Denied);
    }

    #[test]
    fn a_request_the_browser_gave_up_on_stops_being_asked() {
        let dir = tempdir().expect("tempdir");
        let access = ExtensionAccess::open(dir.path());
        let id = access.request().expect("random").expect("request");
        access.expire_abandoned();
        assert_eq!(access.watch_pending().borrow().as_deref(), Some(&*id));

        if let Some(request) = access.state().request.as_mut() {
            request.last_polled = Instant::now()
                .checked_sub(ABANDONED_AFTER)
                .expect("the clock has run for ten seconds");
        }
        access.expire_abandoned();
        assert_eq!(*access.watch_pending().borrow(), None);
        assert!(!access.answer(&id, true).expect("too late"));
    }

    #[test]
    fn stays_connected_across_restarts_until_disconnected() {
        let dir = tempdir().expect("tempdir");
        let token = approved_token(&ExtensionAccess::open(dir.path()));

        let reopened = ExtensionAccess::open(dir.path());
        assert!(reopened.verify(&token));
        assert_eq!(approved_token(&reopened), token);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(dir.path().join(TOKEN_FILE))
                .expect("token file")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        reopened.disconnect_all().expect("disconnect");
        assert!(!reopened.verify(&token));
        assert!(!ExtensionAccess::open(dir.path()).verify(&token));
        assert_ne!(approved_token(&reopened), token);
    }
}
