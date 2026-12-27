use clap::Parser;
use inkling_core::logging::init_tracing;
use inkling_desktop::{DesktopConfig, RunningDesktopHost};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "inkling-desktop",
    version,
    about = "Inkling Tauri v2 desktop application"
)]
struct Args {
    /// Library directory path.
    #[arg(long, env = "INKLING_LIBRARY_DIR")]
    library_directory: Option<PathBuf>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    init_tracing(false);
    let args = Args::parse();
    let lib_dir = args.library_directory.unwrap_or_else(|| {
        std::env::var_os("HOME").map_or_else(
            || PathBuf::from(".inkling"),
            |h| PathBuf::from(h).join(".inkling"),
        )
    });

    let host = RunningDesktopHost::start(DesktopConfig::for_library(lib_dir)).await?;
    tracing::info!(
        rpc = %host.info.rpc_base_url,
        mcp = %host.info.mcp_http_url,
        "inkling-desktop embedded backend ready"
    );

    let _ = tokio::signal::ctrl_c().await;
    host.shutdown().await;
    Ok(())
}
