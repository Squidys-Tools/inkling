use clap::Parser;
use inkling_core::logging::init_tracing;
use inkling_desktop::{DesktopConfig, RunningDesktopHost};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "inkling-desktop",
    version,
    about = "Inkling embedded local backend host"
)]
struct Args {
    /// Library directory path.
    #[arg(long, env = "INKLING_LIBRARY_DIR")]
    library_directory: Option<PathBuf>,
}

fn resolve_library_dir(override_dir: Option<PathBuf>) -> PathBuf {
    override_dir.unwrap_or_else(|| {
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map_or_else(
                || PathBuf::from(".inkling"),
                |h| PathBuf::from(h).join(".inkling"),
            )
    })
}

/// The earlier app's own folder is looked in only for the default library: someone
/// who names a folder is asking for that one.
fn desktop_config(override_dir: Option<PathBuf>) -> DesktopConfig {
    let default_library = override_dir.is_none();
    let mut config = DesktopConfig::for_library(resolve_library_dir(override_dir));
    if default_library {
        config
            .earlier_libraries
            .extend(inkling_core::earlier_app_library());
    }
    config
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    init_tracing(false);
    let args = Args::parse();
    let config = desktop_config(args.library_directory);

    let host = RunningDesktopHost::start(config).await?;
    tracing::info!(
        rpc = %host.info.rpc_base_url,
        mcp = %host.info.mcp_http_url,
        "inkling-desktop embedded backend ready"
    );

    let _ = tokio::signal::ctrl_c().await;
    host.shutdown().await;
    Ok(())
}
