//! Native Inkling desktop binary powered by Anomaly Rune and the embedded Rust backend.

#![forbid(unsafe_code)]

use clap::Parser;
use inkling_app::host::{
    DesktopArgs, boot_desktop_session, on_quit_cleanup, shutdown_kept_session, stage_boot_error,
    take_staged_init,
};
use inkling_app::{app_spec, build_native_menu_items, platform};
use inkling_core::logging::init_tracing;
use rune::App;
use std::time::Duration;

/// The backend gets 5 s to stop; the rest is for unpacking an update.
const QUIT_LIMIT: Duration = Duration::from_secs(20);

fn main() {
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
        .chrome(platform::window_chrome(platform::current_platform()))
        .on_quit_cleanup(QUIT_LIMIT, on_quit_cleanup);
    for item in build_native_menu_items() {
        app = app.menu_item(item);
    }
    if let Some(session) = session {
        session.keep_for(&app.handle());
    }
    app.run();
    shutdown_kept_session();
}
