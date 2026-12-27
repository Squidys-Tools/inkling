use clap::Parser;
use inkling_core::logging::init_tracing;
use inkling_signal::{SignalState, build_signal_router};
use std::net::SocketAddr;
use tokio::net::TcpListener;

#[derive(Debug, Parser)]
#[command(
    name = "inkling-signal",
    version,
    about = "WebRTC signaling relay for inkling"
)]
struct Args {
    #[arg(long, default_value = "127.0.0.1:8787")]
    listen: SocketAddr,
    #[arg(long)]
    json_logs: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    init_tracing(args.json_logs);
    let listener = TcpListener::bind(args.listen).await?;
    tracing::info!(bound = %listener.local_addr()?, "inkling-signal listening");
    axum::serve(listener, build_signal_router(SignalState::default()))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
