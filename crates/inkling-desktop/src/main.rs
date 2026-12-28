#![cfg_attr(
    all(feature = "tauri-gui", not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

use clap::Parser;
use inkling_core::logging::init_tracing;
use inkling_desktop::{DesktopConfig, RunningDesktopHost};
#[cfg(feature = "tauri-gui")]
use inkling_updater::{InstallTarget, Package, Quit};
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
    let context = tauri::generate_context!();
    let mut config = DesktopConfig::for_library(lib_dir);
    config.install_target = install_target();
    let host = rt.block_on(RunningDesktopHost::start(config))?;
    let mut quit_requests = host.state.updater.quit_requests();
    let runtime = rt.handle().clone();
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

    let app = tauri::Builder::default()
        .setup(move |app| {
            let handle = app.handle().clone();
            runtime.spawn(async move {
                if let Ok(quit) = quit_requests.wait_for(Option::is_some).await {
                    match *quit {
                        Some(Quit::Restart) => handle.request_restart(),
                        _ => handle.exit(0),
                    }
                }
            });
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
        .build(context)?;

    // `run` never returns, so everything that must happen on the way out happens here.
    let mut host = Some(host);
    app.run(move |_, event| {
        if let tauri::RunEvent::Exit = event
            && let Some(host) = host.take()
        {
            rt.block_on(host.quit());
        }
    });
    Ok(())
}

/// Which installed copy of inkling this process is, going by how it was bundled.
#[cfg(feature = "tauri-gui")]
fn install_target() -> Option<InstallTarget> {
    use tauri::utils::{config::BundleType, platform::bundle_type};

    let package = match bundle_type()? {
        BundleType::AppImage => Package::AppImage,
        BundleType::App | BundleType::Dmg => Package::MacApp,
        BundleType::Nsis => Package::Nsis,
        BundleType::Msi => Package::Msi,
        _ => return None,
    };
    let env_path = |name| std::env::var_os(name).map(PathBuf::from);
    InstallTarget::detect(
        Some(package),
        &std::env::current_exe().ok()?,
        env_path("APPIMAGE").as_deref(),
        env_path("APPDIR").as_deref(),
    )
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
