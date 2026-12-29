//! Native Inkling desktop binary powered by Anomaly Rune and the embedded Rust backend.

#![forbid(unsafe_code)]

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
    if let Some(session) = &session {
        session.attach_window(app.handle());
    }
    app.run();

    if let Some(session) = session {
        session.shutdown();
    }
}
