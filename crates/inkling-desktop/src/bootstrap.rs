use crate::config::DesktopConfig;
use inkling_ai::Embedder;
use inkling_core::LibraryPaths;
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

const SHUTDOWN_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Debug, Error)]
pub enum DesktopError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("path error: {0}")]
    Path(#[from] inkling_core::PathError),
    #[error("database error: {0}")]
    Db(#[from] inkling_db::DbError),
}

/// Connection bootstrap handoff exposed by the embedded desktop host on startup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopBootstrapInfo {
    pub rpc_base_url: String,
    pub mcp_http_url: String,
    pub pairing_token: String,
    pub version: String,
}

/// A second listener on the first free receiver port. With all of them taken the app still
/// runs, and the extension saves through `inkling://` links.
async fn bind_receiver(config: &DesktopConfig) -> Option<TcpListener> {
    for &port in &config.receiver_ports {
        if let Ok(listener) = TcpListener::bind((config.bind_addr.ip(), port)).await {
            return Some(listener);
        }
    }
    None
}

fn serve(
    listener: TcpListener,
    state: &AppState,
    mut stop: watch::Receiver<bool>,
) -> JoinHandle<()> {
    let app = build_router(state.clone());
    let shutdown_token = state.shutdown.clone();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                while !*stop.borrow() {
                    if stop.changed().await.is_err() {
                        break;
                    }
                }
                shutdown_token.cancel();
            })
            .await;
    })
}

/// Running in-process Rust backend owned by the native desktop host.
///
/// Eliminates sidecar IPC by running `ConnectRPC`, `/mcp`, and background workers in-process.
pub struct RunningDesktopHost {
    pub info: DesktopBootstrapInfo,
    pub bound_addr: SocketAddr,
    /// Where the browser extension finds this process, if one of its ports was free.
    pub receiver_addr: Option<SocketAddr>,
    pub state: AppState,
    shutdown_tx: watch::Sender<bool>,
    server_handle: JoinHandle<()>,
    receiver_handle: Option<JoinHandle<()>>,
    worker_handle: JoinHandle<()>,
    updater_handle: Option<JoinHandle<()>>,
    earlier_handle: JoinHandle<()>,
}

impl std::fmt::Debug for RunningDesktopHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunningDesktopHost")
            .field("bound_addr", &self.bound_addr)
            .field("info", &self.info)
            .finish_non_exhaustive()
    }
}

impl RunningDesktopHost {
    /// Boots the embedded loopback server, job workers, and scheduled update checker.
    ///
    /// Serves `ConnectRPC` and `/mcp` over Axum on loopback.
    ///
    /// # Errors
    /// Returns [`DesktopError`] if library directory creation, SQLite migration, or bind fails.
    pub async fn start(config: DesktopConfig) -> Result<Self, DesktopError> {
        Self::boot(config, None).await
    }

    /// [`Self::start`] with another search model, so tests run without the download.
    #[cfg(test)]
    pub(crate) async fn start_with_embedder(
        config: DesktopConfig,
        embedder: Arc<dyn Embedder>,
    ) -> Result<Self, DesktopError> {
        Self::boot(config, Some(embedder)).await
    }

    async fn boot(
        config: DesktopConfig,
        embedder: Option<Arc<dyn Embedder>>,
    ) -> Result<Self, DesktopError> {
        let paths = LibraryPaths::new(&config.library_directory);
        paths.ensure_dirs()?;
        let db = LibraryDb::open(paths.database()).await?;

        let listener = TcpListener::bind(config.bind_addr).await?;
        let bound_addr = listener.local_addr()?;

        let rpc_base_url = format!("http://{bound_addr}");
        let mcp_http_url = format!("{rpc_base_url}/mcp");

        let mut state = AppState::new(db.clone(), paths.clone());
        state.mcp_http_url.clone_from(&mcp_http_url);
        if let Some(updater) = Arc::get_mut(&mut state.updater) {
            updater.set_install_target(config.install_target.clone());
        }
        if let Some(embedder) = embedder {
            state.embedder = embedder;
        }
        let pairing_token = state.current_pairing_token();
        // Before the window can ask whether to welcome someone who has used inkling for months.
        let earlier_handle =
            inkling_server::bring_over_earlier_libraries(&state, config.earlier_libraries.clone())
                .await;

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
                .with_changes(state.changes.clone())
                .with_pictures(Arc::clone(&state.pictures)),
        );
        let worker_handle = runner.spawn(shutdown_rx.clone());

        let updater_handle = config.check_updates_on_start.then(|| {
            state
                .updater
                .spawn_scheduler(config.update_check_interval, shutdown_rx.clone())
        });

        let server_handle = serve(listener, &state, shutdown_rx.clone());
        let receiver = bind_receiver(&config).await;
        let receiver_addr = receiver.as_ref().and_then(|r| r.local_addr().ok());
        let receiver_handle = receiver.map(|listener| serve(listener, &state, shutdown_rx.clone()));

        let info = DesktopBootstrapInfo {
            rpc_base_url,
            mcp_http_url,
            pairing_token,
            version: env!("CARGO_PKG_VERSION").to_owned(),
        };

        Ok(Self {
            info,
            bound_addr,
            receiver_addr,
            state,
            shutdown_tx,
            server_handle,
            receiver_handle,
            worker_handle,
            updater_handle,
            earlier_handle,
        })
    }

    /// The host's way out: stops the backend, then lets the updater install what it
    /// was waiting to. A request still open after a few seconds is abandoned.
    pub async fn quit(self) {
        let updater = Arc::clone(&self.state.updater);
        if tokio::time::timeout(SHUTDOWN_LIMIT, self.shutdown())
            .await
            .is_err()
        {
            tracing::warn!("backend did not stop in time");
        }
        updater.finish_on_exit().await;
    }

    /// Returns once an earlier library, if there is one, has been copied in. For a
    /// shell that reads the library once instead of watching it change.
    pub async fn earlier_library_brought_over(&mut self) {
        let finished = tokio::spawn(async {});
        let _ = std::mem::replace(&mut self.earlier_handle, finished).await;
    }

    /// Gracefully stops the embedded HTTP/`ConnectRPC`/`/mcp` server, job workers, and updater.
    pub async fn shutdown(self) {
        self.state.shutdown.cancel();
        self.state.updater.cancel_download().await;
        let _ = self.shutdown_tx.send(true);
        let _ = self.server_handle.await;
        if let Some(handle) = self.receiver_handle {
            let _ = handle.await;
        }
        let _ = self.earlier_handle.await;
        let _ = self.worker_handle.await;
        if let Some(handle) = self.updater_handle {
            let _ = handle.await;
        }
    }
}
