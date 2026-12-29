//! `inkling-library` background service daemon powered by `clap`, `SeaORM`, `ConnectRPC`,
//! official `rmcp` (`/mcp`), multi-lane `inkling-jobs`, and scheduled GitHub Releases updates.

use clap::Parser;
use inkling_core::LibraryPaths;
use inkling_core::logging::init_tracing;
use inkling_db::LibraryDb;
use inkling_fetch::FetchOptions;
use inkling_jobs::{JobContext, JobRunner};
use inkling_server::{AppState, build_router};
use inkling_updater::DEFAULT_CHECK_INTERVAL;
use std::fmt::Write as _;
use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::watch;

#[derive(Debug, Parser)]
#[command(
    name = "inkling-library",
    version,
    about = "inkling background library service"
)]
struct Args {
    /// Path to the local inkling library directory.
    #[arg(long)]
    library_directory: PathBuf,

    /// Loopback bind address for `ConnectRPC`, `/mcp`, and asset serving.
    #[arg(long, default_value = "127.0.0.1:0")]
    listen: SocketAddr,

    /// Emit JSON-formatted structured logs.
    #[arg(long)]
    json_logs: bool,

    /// Fast background worker lane concurrency.
    #[arg(long, default_value_t = 3)]
    fast_workers: usize,

    /// Heavy background worker lane concurrency (PDF/EPUB/OCR/embeddings).
    #[arg(long, default_value_t = 1)]
    heavy_workers: usize,
}

fn format_mcp_http_url(bound: SocketAddr) -> String {
    let mut url = String::with_capacity(40);
    let _ = write!(url, "http://{bound}/mcp");
    url
}

const fn clamp_worker_counts(fast_workers: usize, heavy_workers: usize) -> (usize, usize) {
    let fast = if fast_workers == 0 { 1 } else { fast_workers };
    let heavy = if heavy_workers == 0 { 1 } else { heavy_workers };
    (fast, heavy)
}

fn verify_library_health(paths: &LibraryPaths) -> io::Result<()> {
    if !paths.root().is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "library root directory is missing",
        ));
    }
    if !paths.assets_dir().is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "library assets directory is missing",
        ));
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    init_tracing(args.json_logs);

    let paths = LibraryPaths::new(args.library_directory);
    paths.ensure_dirs()?;
    verify_library_health(&paths)?;
    let db = LibraryDb::open(paths.database()).await?;

    let listener = TcpListener::bind(args.listen).await?;
    let bound = listener.local_addr()?;

    let mut state = AppState::new(db.clone(), paths.clone());
    state.mcp_http_url = format_mcp_http_url(bound);

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let (fast_workers, heavy_workers) = clamp_worker_counts(args.fast_workers, args.heavy_workers);

    let job_ctx = Arc::new(JobContext {
        db: Arc::new(db),
        paths: Arc::new(paths),
        embedder: Arc::clone(&state.embedder),
        ocr: Arc::clone(&state.ocr),
        fetch_options: FetchOptions::default(),
    });
    let runner = Arc::new(
        JobRunner::new(job_ctx, fast_workers, heavy_workers)
            .with_changes(state.changes.clone())
            .with_pictures(Arc::clone(&state.pictures)),
    );
    let worker_handle = runner.spawn(shutdown_rx.clone());
    let updater_handle = state
        .updater
        .spawn_scheduler(DEFAULT_CHECK_INTERVAL, shutdown_rx);

    tracing::info!(%bound, mcp = %state.mcp_http_url, "inkling-library listening");

    // A library folder from the earlier app, served as it is, holds that app's database.
    let earlier_handle = inkling_server::bring_over_earlier_libraries(
        &state,
        vec![state.paths.root().to_path_buf()],
    )
    .await;

    let shutdown_token = state.shutdown.clone();
    let app = build_router(state);
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = tokio::signal::ctrl_c().await;
            shutdown_token.cancel();
            let _ = shutdown_tx.send(true);
        })
        .await?;

    let _ = earlier_handle.await;
    let _ = worker_handle.await;
    let _ = updater_handle.await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_mcp_http_url_and_clamps_worker_counts() {
        let v4: SocketAddr = "127.0.0.1:41930".parse().expect("ipv4");
        assert_eq!(format_mcp_http_url(v4), "http://127.0.0.1:41930/mcp");

        let v6: SocketAddr = "[::1]:41930".parse().expect("ipv6");
        assert_eq!(format_mcp_http_url(v6), "http://[::1]:41930/mcp");

        assert_eq!(clamp_worker_counts(0, 0), (1, 1));
        assert_eq!(clamp_worker_counts(3, 2), (3, 2));
    }

    #[test]
    fn verifies_library_health_directories_cleanly() {
        let root =
            std::env::temp_dir().join(format!("inkling-svc-health-{}", inkling_core::new_id()));
        let paths = LibraryPaths::new(&root);
        assert!(verify_library_health(&paths).is_err());

        paths.ensure_dirs().expect("ensure dirs");
        assert!(verify_library_health(&paths).is_ok());

        let _ = std::fs::remove_dir_all(&root);
    }
}
