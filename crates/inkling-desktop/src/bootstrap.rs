use crate::config::DesktopConfig;
use inkling_ai::Embedder;
use inkling_core::{LibraryPaths, random_alphanumeric_token};
use inkling_db::LibraryDb;
use inkling_fetch::FetchOptions;
use inkling_jobs::{JobContext, JobRunner};
use inkling_server::{AppState, build_router};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::Arc;
use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;

#[derive(Debug, Error)]
pub enum DesktopError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("path error: {0}")]
    Path(#[from] inkling_core::PathError),
    #[error("database error: {0}")]
    Db(#[from] inkling_db::DbError),
}

/// Connection bootstrap handoff injected into the Tauri v2 `WebView` window on startup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopBootstrapInfo {
    pub rpc_base_url: String,
    pub mcp_http_url: String,
    pub pairing_token: String,
    pub version: String,
}

/// Running in-process Rust backend owned by the Tauri v2 desktop host.
/// Eliminates Node.js/Electron and sidecar IPC completely.
pub struct RunningDesktopHost {
    pub info: DesktopBootstrapInfo,
    pub bound_addr: SocketAddr,
    pub state: AppState,
    shutdown_tx: watch::Sender<bool>,
    server_handle: JoinHandle<()>,
    worker_handle: JoinHandle<()>,
    updater_handle: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for RunningDesktopHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunningDesktopHost")
            .field("bound_addr", &self.bound_addr)
            .field("info", &self.info)
            .finish_non_exhaustive()
    }
}

/// The backend's loopback address and pairing token, taken before the library opens,
/// so the window can be built while the library starts behind it.
#[derive(Debug)]
pub struct ReservedHost {
    pub info: DesktopBootstrapInfo,
    listener: std::net::TcpListener,
}

impl ReservedHost {
    /// Opens the library and starts serving on the reserved address. Calls the window
    /// makes before then wait in the listener's queue instead of failing.
    ///
    /// # Errors
    /// Returns [`DesktopError`] if library directory creation or SQLite migration fails.
    pub async fn start(self, config: DesktopConfig) -> Result<RunningDesktopHost, DesktopError> {
        RunningDesktopHost::boot(self, config, None).await
    }
}

impl RunningDesktopHost {
    /// Binds the loopback address and picks the pairing token without touching the
    /// library, so it takes a moment and can run before the window is built.
    ///
    /// # Errors
    /// Returns [`DesktopError`] if the bind fails or no random token can be made.
    pub fn reserve(config: &DesktopConfig) -> Result<ReservedHost, DesktopError> {
        let listener = std::net::TcpListener::bind(config.bind_addr)?;
        listener.set_nonblocking(true)?;
        let bound_addr = listener.local_addr()?;
        let pairing_token =
            random_alphanumeric_token(32).map_err(|err| std::io::Error::other(err.to_string()))?;
        let rpc_base_url = format!("http://{bound_addr}");
        let mcp_http_url = format!("{rpc_base_url}/mcp");
        Ok(ReservedHost {
            info: DesktopBootstrapInfo {
                rpc_base_url,
                mcp_http_url,
                pairing_token,
                version: env!("CARGO_PKG_VERSION").to_owned(),
            },
            listener,
        })
    }

    /// Boots the in-process `ConnectRPC` + `/mcp` Axum server, multi-lane background jobs,
    /// and scheduled GitHub Releases update checker on loopback.
    ///
    /// # Errors
    /// Returns [`DesktopError`] if library directory creation, SQLite migration, or bind fails.
    pub async fn start(config: DesktopConfig) -> Result<Self, DesktopError> {
        let reserved = Self::reserve(&config)?;
        Self::boot(reserved, config, None).await
    }

    /// [`Self::start`] with another search model, so tests run without the download.
    #[cfg(test)]
    pub(crate) async fn start_with_embedder(
        config: DesktopConfig,
        embedder: Arc<dyn Embedder>,
    ) -> Result<Self, DesktopError> {
        let reserved = Self::reserve(&config)?;
        Self::boot(reserved, config, Some(embedder)).await
    }

    async fn boot(
        reserved: ReservedHost,
        config: DesktopConfig,
        embedder: Option<Arc<dyn Embedder>>,
    ) -> Result<Self, DesktopError> {
        let ReservedHost { info, listener } = reserved;
        let paths = LibraryPaths::new(&config.library_directory);
        paths.ensure_dirs()?;
        let db = LibraryDb::open(paths.database()).await?;

        let listener = TcpListener::from_std(listener)?;
        let bound_addr = listener.local_addr()?;

        let mut state = AppState::new(db.clone(), paths.clone());
        state.mcp_http_url.clone_from(&info.mcp_http_url);
        if let Ok(mut token) = state.pairing_token.lock() {
            token.clone_from(&info.pairing_token);
        }
        if let Some(embedder) = embedder {
            state.embedder = embedder;
        }

        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        let job_ctx = Arc::new(JobContext {
            db: Arc::new(db),
            paths: Arc::new(paths),
            embedder: Arc::clone(&state.embedder),
            ocr: Arc::clone(&state.ocr),
            fetch_options: FetchOptions::default(),
        });
        let runner = Arc::new(
            JobRunner::new(job_ctx, config.fast_workers, config.heavy_workers)
                .with_changes(state.changes.clone()),
        );
        let worker_handle = runner.spawn(shutdown_rx.clone());

        let updater_handle = config.check_updates_on_start.then(|| {
            state
                .updater
                .spawn_scheduler(config.update_check_interval, shutdown_rx.clone())
        });

        let app = build_router(state.clone());
        let shutdown_token = state.shutdown.clone();
        let mut server_shutdown = shutdown_rx;
        let server_handle = tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    while !*server_shutdown.borrow() {
                        if server_shutdown.changed().await.is_err() {
                            break;
                        }
                    }
                    shutdown_token.cancel();
                })
                .await;
        });

        Ok(Self {
            info,
            bound_addr,
            state,
            shutdown_tx,
            server_handle,
            worker_handle,
            updater_handle,
        })
    }

    /// Gracefully stops the embedded HTTP/`ConnectRPC`/`/mcp` server, job workers, and updater.
    pub async fn shutdown(self) {
        self.state.shutdown.cancel();
        let _ = self.shutdown_tx.send(true);
        let _ = self.server_handle.await;
        let _ = self.worker_handle.await;
        if let Some(handle) = self.updater_handle {
            let _ = handle.await;
        }
    }
}
