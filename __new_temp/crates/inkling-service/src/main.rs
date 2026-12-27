//! `inkling-library` background service daemon powered by `clap`, `SeaORM`, and `Axum`.

mod worker;

use clap::Parser;
use inkling_core::LibraryPaths;
use inkling_core::logging::init_tracing;
use inkling_db::LibraryDb;
use inkling_server::{AppState, build_router};
use std::net::SocketAddr;
use std::path::PathBuf;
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

    /// Loopback bind address for HTTP/WebSocket RPC and asset serving.
    #[arg(long, default_value = "127.0.0.1:0")]
    listen: SocketAddr,

    /// Emit JSON-formatted structured logs.
    #[arg(long)]
    json_logs: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    init_tracing(args.json_logs);

    let paths = LibraryPaths::new(&args.library_directory);
    paths.ensure_dirs()?;
    let db = LibraryDb::open(paths.database()).await?;
    let state = AppState::new(db, paths);

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let worker_handle = tokio::spawn(worker::run_job_loop(state.clone(), shutdown_rx));

    let listener = TcpListener::bind(args.listen).await?;
    let bound = listener.local_addr()?;
    tracing::info!(%bound, "inkling-library listening");

    let app = build_router(state);
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = tokio::signal::ctrl_c().await;
            let _ = shutdown_tx.send(true);
        })
        .await?;

    let _ = worker_handle.await;
    Ok(())
}
