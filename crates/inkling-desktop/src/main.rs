#![cfg_attr(
    all(feature = "tauri-gui", not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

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

#[cfg(feature = "tauri-gui")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use tauri::{WebviewUrl, WebviewWindowBuilder};

    init_tracing(false);
    let args = Args::parse();
    let config = desktop_config(args.library_directory);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let host = rt.block_on(RunningDesktopHost::start(config))?;
    tracing::info!(
        rpc = %host.info.rpc_base_url,
        mcp = %host.info.mcp_http_url,
        "inkling-desktop embedded backend ready"
    );

    let platform = if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "windows") {
        "win32"
    } else {
        "linux"
    };
    let bootstrap_json = serde_json::json!({
        "apiUrl": host.info.rpc_base_url,
        "rpcBaseUrl": host.info.rpc_base_url,
        "token": host.info.pairing_token,
        "pairingToken": host.info.pairing_token,
        "mcpHttpUrl": host.info.mcp_http_url,
        "platform": platform,
    });
    let init_script = format!("window.__INKLING_BOOTSTRAP__ = {bootstrap_json};");

    let run_result = tauri::Builder::default()
        // The folder picker behind Export and Restore.
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let mut builder =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("Inkling")
                    .inner_size(1280.0, 840.0)
                    .min_inner_size(820.0, 560.0)
                    .resizable(true)
                    .initialization_script(&init_script);
            #[cfg(target_os = "macos")]
            {
                builder = builder
                    .title_bar_style(tauri::TitleBarStyle::Overlay)
                    .hidden_title(true);
            }
            builder.build()?;
            Ok(())
        })
        .run(tauri::generate_context!());

    rt.block_on(host.shutdown());
    run_result?;
    Ok(())
}

#[cfg(not(feature = "tauri-gui"))]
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
