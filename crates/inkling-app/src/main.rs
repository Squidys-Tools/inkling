//! Native Inkling desktop binary powered by Anomaly Rune and the embedded Rust backend.

#![forbid(unsafe_code)]
// A release build on Windows opens no console window behind the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use clap::Parser;
use inkling_app::host::{DesktopArgs, boot_desktop_session, stage_boot_error, take_staged_init};
use inkling_app::{app_spec, build_native_menu_items, default_init, platform};
use inkling_core::logging::init_tracing;
use rune::App;

/// Returns true when the process was invoked with Rune's built-in headless flags
/// (`--snap`, `--scene`, `--tree`, `--script`, `--list-scenes`, etc.).
fn is_rune_headless_invocation() -> bool {
    std::env::args().skip(1).any(|arg| {
        matches!(
            arg.as_str(),
            "--snap"
                | "--scene"
                | "--tree"
                | "--script"
                | "--list-scenes"
                | "--dump-tree"
                | "--size"
                | "--scale"
        ) || arg.starts_with("--snap=")
            || arg.starts_with("--scene=")
            || arg.starts_with("--tree=")
            || arg.starts_with("--script=")
            || arg.starts_with("--size=")
            || arg.starts_with("--scale=")
    })
}

/// Matches the bundle id and desktop entry the packages install.
const APP_ID: &str = "dev.getinkling.desktop";

/// macOS takes the Dock icon from the bundle; Windows and Linux windows are given it here.
fn set_window_identity() {
    rune::set_app_id(APP_ID);
    if !cfg!(target_os = "macos")
        && let Err(err) =
            rune::set_app_icon(&include_bytes!("../../../packaging/icons/icon.png")[..])
    {
        tracing::warn!("could not set the window icon: {err}");
    }
}

fn main() {
    if is_rune_headless_invocation() {
        let mut app = App::new(app_spec(default_init))
            .chrome(platform::window_chrome(platform::current_platform()));
        for item in build_native_menu_items() {
            app = app.menu_item(item);
        }
        app.run();
        return;
    }

    init_tracing(false);
    set_window_identity();
    let args = DesktopArgs::parse();

    let session = match boot_desktop_session(&args) {
        Ok(session) => Some(session),
        Err(err) => {
            stage_boot_error(format!("Failed to open local library: {err}"));
            None
        }
    };

    let mut app = App::new(app_spec(take_staged_init))
        .chrome(platform::window_chrome(platform::current_platform()));
    for item in build_native_menu_items() {
        app = app.menu_item(item);
    }
    app.run();

    if let Some(session) = session {
        session.shutdown();
    }
}
