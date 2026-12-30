use crate::extension::ExtensionAccess;
use inkling_ai::{Embedder, ImageEmbedder, NomicEmbedder, NomicVision};
use inkling_core::{LibraryPaths, SlidingWindowLimiter, random_alphanumeric_token};
use inkling_db::LibraryDb;
use inkling_db::repo::spaces::DeletedSpaceSnapshot;
use inkling_diagnostics::DiagnosticsBuffer;
use inkling_ocr::{OcrEngine, PaddleEngine};
use inkling_protocol::{AgentAccess, LibraryChange, WebAccess, constant_time_eq};
use inkling_screenshots::ScreenshotConfig;
use inkling_screenshots::capture::ScreenCapture;
use inkling_updater::UpdateController;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

/// Bounded broadcast queue depth for `WatchChanges` change notifications.
pub const CHANGE_BROADCAST_CAPACITY: usize = 256;
/// Maximum concurrent `WatchChanges` subscribers permitted per server instance.
pub const MAX_WATCH_SUBSCRIBERS: usize = 64;
/// Maximum consecutive broadcast lag events before disconnecting an unresponsive subscriber.
pub const MAX_CONSECUTIVE_WATCH_LAGS: u32 = 8;

/// RAII lease representing a bounded `WatchChanges` subscriber slot.
#[derive(Debug)]
pub struct WatchSubscriberLease {
    active: Arc<AtomicUsize>,
}

impl Drop for WatchSubscriberLease {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Shared application state for the native `ConnectRPC` + `/mcp` Axum server.
#[derive(Clone)]
pub struct AppState {
    pub db: LibraryDb,
    pub paths: LibraryPaths,
    /// The search model, shared by searches and the background indexer.
    pub embedder: Arc<dyn Embedder>,
    /// The picture model, for the background indexer.
    pub pictures: Arc<dyn ImageEmbedder>,
    /// Reads the text in pictures.
    pub ocr: Arc<dyn OcrEngine>,
    pub changes: broadcast::Sender<LibraryChange>,
    watch_subscribers: Arc<AtomicUsize>,
    pub deleted_spaces: Arc<Mutex<HashMap<String, DeletedSpaceSnapshot>>>,
    pub pairing_token: Arc<Mutex<String>>,
    pub capture_limiter: Arc<Mutex<SlidingWindowLimiter>>,
    /// The browser extension's own token, and the requests to get it.
    pub extension: Arc<ExtensionAccess>,
    pub agent_access: Arc<Mutex<AgentAccess>>,
    pub web_access: Arc<Mutex<WebAccess>>,
    pub updater: Arc<UpdateController>,
    pub diagnostics: DiagnosticsBuffer,
    pub screenshots: Arc<Mutex<ScreenshotConfig>>,
    /// Region screenshots. Only a desktop host gives it a window system.
    pub screen: Arc<ScreenCapture>,
    pub mcp_http_url: String,
    pub allowed_hosts: Arc<Vec<String>>,
    pub shutdown: CancellationToken,
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("paths", &self.paths)
            .finish_non_exhaustive()
    }
}

/// The version this build compares releases against. A nightly is built with its own
/// (`INKLING_BUILD_VERSION`, set by the release workflow), which the workspace version
/// would rank below every later nightly.
fn running_version() -> &'static str {
    option_env!("INKLING_BUILD_VERSION")
        .filter(|version| !version.is_empty())
        .unwrap_or(env!("CARGO_PKG_VERSION"))
}

impl AppState {
    pub fn new(db: LibraryDb, paths: LibraryPaths) -> Self {
        let (changes, _) = broadcast::channel(CHANGE_BROADCAST_CAPACITY);
        let token = random_alphanumeric_token(32).unwrap_or_else(|_| "dev-token".to_owned());
        let staging_dir = paths.root().join(".updates");
        let updater = Arc::new(
            UpdateController::new(running_version(), staging_dir)
                .with_preferences(paths.root().join("updates.json")),
        );
        let embedder = Arc::new(NomicEmbedder::new(&paths.models_dir()));
        let pictures = Arc::new(NomicVision::new(&paths.models_dir()));
        let ocr = Arc::new(PaddleEngine::new(&paths.models_dir()));
        let extension = Arc::new(ExtensionAccess::open(paths.root()));
        Self {
            db,
            paths,
            embedder,
            pictures,
            ocr,
            changes,
            watch_subscribers: Arc::new(AtomicUsize::new(0)),
            deleted_spaces: Arc::new(Mutex::new(HashMap::new())),
            pairing_token: Arc::new(Mutex::new(token)),
            capture_limiter: Arc::new(Mutex::new(SlidingWindowLimiter::new(
                120,
                Duration::from_secs(60),
            ))),
            extension,
            agent_access: Arc::new(Mutex::new(AgentAccess::default())),
            web_access: Arc::new(Mutex::new(WebAccess {
                enabled: false,
                url: None,
                error: None,
            })),
            updater,
            diagnostics: DiagnosticsBuffer::default(),
            screenshots: Arc::new(Mutex::new(ScreenshotConfig::default())),
            screen: Arc::new(ScreenCapture::default()),
            mcp_http_url: "http://127.0.0.1:41930/mcp".to_owned(),
            allowed_hosts: Arc::new(Vec::new()),
            shutdown: CancellationToken::new(),
        }
    }

    /// Returns `true` if at least one `WatchChanges` subscriber is currently listening.
    #[must_use]
    pub fn has_change_subscribers(&self) -> bool {
        self.changes.receiver_count() > 0
    }

    /// Returns the number of active bounded `WatchChanges` subscriptions.
    #[must_use]
    pub fn active_watch_subscribers(&self) -> usize {
        self.watch_subscribers.load(Ordering::Acquire)
    }

    /// Acquires a bounded `WatchChanges` subscriber slot up to [`MAX_WATCH_SUBSCRIBERS`],
    /// returning `None` when the cap is reached so subscriber floods cannot exhaust memory.
    pub fn try_subscribe_changes(
        &self,
    ) -> Option<(broadcast::Receiver<LibraryChange>, WatchSubscriberLease)> {
        let mut current = self.watch_subscribers.load(Ordering::Acquire);
        loop {
            if current >= MAX_WATCH_SUBSCRIBERS {
                return None;
            }
            match self.watch_subscribers.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    let rx = self.changes.subscribe();
                    let lease = WatchSubscriberLease {
                        active: Arc::clone(&self.watch_subscribers),
                    };
                    return Some((rx, lease));
                }
                Err(observed) => current = observed,
            }
        }
    }

    pub fn emit(&self, change: LibraryChange) {
        if self.has_change_subscribers() {
            let _ = self.changes.send(change);
        }
    }

    /// Emits a single-item `ItemsChanged` notification only when subscribers are active,
    /// avoiding `Vec` and `String` allocations when nobody is watching.
    pub fn emit_item_changed(&self, id: &str) {
        if self.has_change_subscribers() {
            let _ = self.changes.send(LibraryChange::ItemsChanged {
                ids: vec![id.to_owned()],
            });
        }
    }

    /// Emits an `ItemsRemoved` notification only when `ids` is non-empty and subscribers are active.
    pub fn emit_items_removed(&self, ids: &[String]) {
        if !ids.is_empty() && self.has_change_subscribers() {
            let _ = self
                .changes
                .send(LibraryChange::ItemsRemoved { ids: ids.to_vec() });
        }
    }

    /// Coalesces and emits a batch of change notifications, short-circuiting when no subscribers exist.
    pub fn emit_batch(&self, changes: Vec<LibraryChange>) {
        if changes.is_empty() || !self.has_change_subscribers() {
            return;
        }
        for change in coalesce_library_changes(changes) {
            let _ = self.changes.send(change);
        }
    }

    pub fn current_pairing_token(&self) -> String {
        self.pairing_token
            .lock()
            .map_or_default(|guard| guard.clone())
    }

    /// Returns `true` when a non-empty pairing token is currently configured.
    #[must_use]
    pub fn has_pairing_token(&self) -> bool {
        self.pairing_token
            .lock()
            .is_ok_and(|guard| !guard.is_empty())
    }

    /// Compares a candidate bearer token against the active pairing token in constant time
    /// without cloning the stored secret `String`.
    #[must_use]
    pub fn verify_pairing_token(&self, candidate: &str) -> bool {
        self.pairing_token
            .lock()
            .is_ok_and(|guard| !guard.is_empty() && constant_time_eq(candidate, &guard))
    }

    pub fn rotate_pairing_token(&self) -> String {
        let next = random_alphanumeric_token(32).unwrap_or_else(|_| "rotated-token".to_owned());
        if let Ok(mut guard) = self.pairing_token.lock() {
            guard.clone_from(&next);
        }
        next
    }

    pub fn current_web_access(&self) -> WebAccess {
        self.web_access.lock().map_or(
            WebAccess {
                enabled: false,
                url: None,
                error: None,
            },
            |guard| guard.clone(),
        )
    }

    /// Returns a clone of this state configured with additional allowed `Host` header hostnames
    /// (beyond the built-in loopback defaults `localhost`, `127.0.0.1`, and `[::1]`).
    #[must_use]
    pub fn with_allowed_hosts(mut self, hosts: Vec<String>) -> Self {
        let normalized = hosts
            .into_iter()
            .map(|h| h.trim().to_ascii_lowercase())
            .filter(|h| !h.is_empty())
            .collect();
        self.allowed_hosts = Arc::new(normalized);
        self
    }

    pub fn current_agent_access(&self) -> AgentAccess {
        self.agent_access.lock().map_or_default(|guard| *guard)
    }
}

fn append_unique_ids(target: &mut Vec<String>, incoming: Vec<String>) {
    target.reserve(incoming.len());
    for id in incoming {
        if !target.contains(&id) {
            target.push(id);
        }
    }
}

fn dedupe_ids(ids: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(ids.len());
    append_unique_ids(&mut out, ids);
    out
}

/// Coalesces consecutive compatible [`LibraryChange`] events and deduplicates item IDs
/// into a preallocated event batch.
#[must_use]
pub fn coalesce_library_changes(changes: Vec<LibraryChange>) -> Vec<LibraryChange> {
    let mut out: Vec<LibraryChange> = Vec::with_capacity(changes.len());
    for change in changes {
        match change {
            LibraryChange::ItemsChanged { ids } => {
                if ids.is_empty() {
                    continue;
                }
                if let Some(LibraryChange::ItemsChanged { ids: prev }) = out.last_mut() {
                    append_unique_ids(prev, ids);
                } else {
                    out.push(LibraryChange::ItemsChanged {
                        ids: dedupe_ids(ids),
                    });
                }
            }
            LibraryChange::ItemsRemoved { ids } => {
                if ids.is_empty() {
                    continue;
                }
                if let Some(LibraryChange::ItemsRemoved { ids: prev }) = out.last_mut() {
                    append_unique_ids(prev, ids);
                } else {
                    out.push(LibraryChange::ItemsRemoved {
                        ids: dedupe_ids(ids),
                    });
                }
            }
            LibraryChange::JobsChanged { item_ids } => {
                if item_ids.is_empty() {
                    continue;
                }
                if let Some(LibraryChange::JobsChanged { item_ids: prev }) = out.last_mut() {
                    append_unique_ids(prev, item_ids);
                } else {
                    out.push(LibraryChange::JobsChanged {
                        item_ids: dedupe_ids(item_ids),
                    });
                }
            }
            LibraryChange::SpacesChanged {} => {
                if !matches!(out.last(), Some(LibraryChange::SpacesChanged {})) {
                    out.push(LibraryChange::SpacesChanged {});
                }
            }
            LibraryChange::LibraryReplaced {} => {
                if !matches!(out.last(), Some(LibraryChange::LibraryReplaced {})) {
                    out.push(LibraryChange::LibraryReplaced {});
                }
            }
            LibraryChange::SearchIndexReady {} => {
                if !matches!(out.last(), Some(LibraryChange::SearchIndexReady {})) {
                    out.push(LibraryChange::SearchIndexReady {});
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn coalesces_consecutive_change_notifications_and_deduplicates_ids() {
        let batch = vec![
            LibraryChange::ItemsChanged {
                ids: vec!["a".to_owned(), "b".to_owned()],
            },
            LibraryChange::ItemsChanged {
                ids: vec!["b".to_owned(), "c".to_owned()],
            },
            LibraryChange::SpacesChanged {},
            LibraryChange::SpacesChanged {},
            LibraryChange::ItemsRemoved {
                ids: vec!["x".to_owned()],
            },
            LibraryChange::ItemsRemoved {
                ids: vec!["x".to_owned(), "y".to_owned()],
            },
            LibraryChange::ItemsChanged { ids: Vec::new() },
        ];
        let coalesced = coalesce_library_changes(batch);
        assert_eq!(coalesced.len(), 3);
        match &coalesced[0] {
            LibraryChange::ItemsChanged { ids } => assert_eq!(ids, &["a", "b", "c"]),
            other => panic!("expected ItemsChanged, got {other:?}"),
        }
        assert!(matches!(coalesced[1], LibraryChange::SpacesChanged {}));
        match &coalesced[2] {
            LibraryChange::ItemsRemoved { ids } => assert_eq!(ids, &["x", "y"]),
            other => panic!("expected ItemsRemoved, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn emit_batch_short_circuits_without_subscribers_and_delivers_coalesced_events() {
        let dir = tempdir().expect("tempdir");
        let paths = LibraryPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");
        let db = LibraryDb::open_in_memory().await.expect("db");
        let state = AppState::new(db, paths);

        assert!(!state.has_change_subscribers());
        state.emit_item_changed("no-listener");

        let mut rx = state.changes.subscribe();
        assert!(state.has_change_subscribers());
        state.emit_batch(vec![
            LibraryChange::ItemsChanged {
                ids: vec!["1".to_owned()],
            },
            LibraryChange::ItemsChanged {
                ids: vec!["2".to_owned()],
            },
        ]);
        let received = rx.recv().await.expect("coalesced event");
        match received {
            LibraryChange::ItemsChanged { ids } => assert_eq!(ids, &["1", "2"]),
            other => panic!("expected ItemsChanged, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn verifies_pairing_token_in_place_across_rotations() {
        let dir = tempdir().expect("tempdir");
        let paths = LibraryPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");
        let db = LibraryDb::open_in_memory().await.expect("db");
        let state = AppState::new(db, paths);

        let initial = state.current_pairing_token();
        assert!(state.verify_pairing_token(&initial));
        assert!(!state.verify_pairing_token(""));
        assert!(!state.verify_pairing_token("wrong-token"));

        let rotated = state.rotate_pairing_token();
        assert!(!state.verify_pairing_token(&initial));
        assert!(state.verify_pairing_token(&rotated));
    }
}
