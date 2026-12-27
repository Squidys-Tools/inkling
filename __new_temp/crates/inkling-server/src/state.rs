use inkling_core::{LibraryPaths, SlidingWindowLimiter, random_alphanumeric_token};
use inkling_db::LibraryDb;
use inkling_db::repo::spaces::DeletedSpaceSnapshot;
use inkling_protocol::{AgentAccess, LibraryChange, WebAccess};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::broadcast;

/// Shared application state for the Axum HTTP/WS server and RPC dispatcher.
#[derive(Debug, Clone)]
pub struct AppState {
    pub db: LibraryDb,
    pub paths: LibraryPaths,
    pub changes: broadcast::Sender<LibraryChange>,
    pub deleted_spaces: Arc<Mutex<HashMap<String, DeletedSpaceSnapshot>>>,
    pub pairing_token: Arc<Mutex<String>>,
    pub capture_limiter: Arc<Mutex<SlidingWindowLimiter>>,
    pub agent_access: Arc<Mutex<AgentAccess>>,
    pub web_access: Arc<Mutex<WebAccess>>,
}

impl AppState {
    pub fn new(db: LibraryDb, paths: LibraryPaths) -> Self {
        let (changes, _) = broadcast::channel(256);
        let token = random_alphanumeric_token(32).unwrap_or_else(|_| "dev-token".to_owned());
        Self {
            db,
            paths,
            changes,
            deleted_spaces: Arc::new(Mutex::new(HashMap::new())),
            pairing_token: Arc::new(Mutex::new(token)),
            capture_limiter: Arc::new(Mutex::new(SlidingWindowLimiter::new(
                120,
                Duration::from_secs(60),
            ))),
            agent_access: Arc::new(Mutex::new(AgentAccess::default())),
            web_access: Arc::new(Mutex::new(WebAccess {
                enabled: false,
                url: None,
                error: None,
            })),
        }
    }

    pub fn emit(&self, change: LibraryChange) {
        let _ = self.changes.send(change);
    }

    pub fn current_pairing_token(&self) -> String {
        self.pairing_token
            .lock()
            .map_or_default(|guard| guard.clone())
    }

    pub fn rotate_pairing_token(&self) -> String {
        let next = random_alphanumeric_token(32).unwrap_or_else(|_| "rotated-token".to_owned());
        if let Ok(mut guard) = self.pairing_token.lock() {
            guard.clone_from(&next);
        }
        next
    }
}

impl AppState {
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
}
