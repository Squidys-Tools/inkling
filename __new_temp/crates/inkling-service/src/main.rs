//! `inkling-library` background service daemon powered by `clap`, `SeaORM`, `ConnectRPC`,
//! official `rmcp` (`/mcp`), multi-lane `inkling-jobs`, and scheduled GitHub Releases updates.

use clap::Parser;
use inkling_ai::HashingEmbedder;
use inkling_core::LibraryPaths;
use inkling_core::logging::init_tracing;
use inkling_db::LibraryDb;
use inkling_fetch::FetchOptions;
use inkling_jobs::{JobContext, JobRunner};
use inkling_server::{AppState, build_router};
use inkling_updater::DEFAULT_CHECK_INTERVAL;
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

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    init_tracing(args.json_logs);

    let paths = LibraryPaths::new(&args.library_directory);
    paths.ensure_dirs()?;
    let db = LibraryDb::open(paths.database()).await?;

    let listener = TcpListener::bind(args.listen).await?;
    let bound = listener.local_addr()?;

    let mut state = AppState::new(db.clone(), paths.clone());
    state.mcp_http_url = format!("http://{bound}/mcp");

    let (shutdown_tx, shutdown_rx) = watch::channel(false);

    let job_ctx = Arc::new(JobContext {
        db: Arc::new(db),
        paths: Arc::new(paths),
        embedder: Arc::new(HashingEmbedder::default()),
        fetch_options: FetchOptions::default(),
    });
    let runner = Arc::new(JobRunner::new(
        job_ctx,
        args.fast_workers,
        args.heavy_workers,
    ));
    let worker_handle = runner.spawn(shutdown_rx.clone());
    let updater_handle = state
        .updater
        .spawn_scheduler(DEFAULT_CHECK_INTERVAL, shutdown_rx);

    tracing::info!(%bound, mcp = %state.mcp_http_url, "inkling-library listening");

    let shutdown_token = state.shutdown.clone();
    let app = build_router(state);
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = tokio::signal::ctrl_c().await;
            shutdown_token.cancel();
            let _ = shutdown_tx.send(true);
        })
        .await?;

    let _ = worker_handle.await;
    let _ = updater_handle.await;
    Ok(())
}
