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

#[cfg(feature = "tauri-gui")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use tauri::{WebviewUrl, WebviewWindowBuilder};

    init_tracing(false);
    let args = Args::parse();
    let lib_dir = resolve_library_dir(args.library_directory);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    // The library opens while the window and its web view start, which takes far
    // longer; the page's first calls wait in the reserved listener's queue.
    let config = DesktopConfig::for_library(lib_dir);
    let reserved = RunningDesktopHost::reserve(&config)?;
    let info = reserved.info.clone();
    let host_task = rt.spawn(async move {
        let host = reserved.start(config).await;
        match &host {
            Ok(host) => tracing::info!(
                rpc = %host.info.rpc_base_url,
                mcp = %host.info.mcp_http_url,
                "inkling-desktop embedded backend ready"
            ),
            Err(err) => tracing::error!(%err, "inkling-desktop embedded backend failed to start"),
        }
        host
    });

    let platform = if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "windows") {
        "win32"
    } else {
        "linux"
    };
    let bootstrap_json = serde_json::json!({
        "apiUrl": info.rpc_base_url,
        "rpcBaseUrl": info.rpc_base_url,
        "token": info.pairing_token,
        "pairingToken": info.pairing_token,
        "mcpHttpUrl": info.mcp_http_url,
        "platform": platform,
    });
    let init_script = format!(
        "window.__INKLING_BOOTSTRAP__ = {bootstrap_json};\n{}",
        include_str!("first_cards.js")
    );

    let run_result = tauri::Builder::default()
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

    if let Ok(Ok(host)) = rt.block_on(host_task) {
        rt.block_on(host.shutdown());
    }
    run_result?;
    Ok(())
}

#[cfg(not(feature = "tauri-gui"))]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    init_tracing(false);
    let args = Args::parse();
    let lib_dir = resolve_library_dir(args.library_directory);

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
