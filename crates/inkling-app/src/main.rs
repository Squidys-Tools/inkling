//! Native Inkling desktop binary powered by Anomaly Rune and the embedded Rust backend.

#![forbid(unsafe_code)]
// Without this Windows opens a console beside the window. Debug builds keep it for logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use clap::Parser;
use inkling_app::host::{
    DesktopArgs, LiveDesktopSession, boot_desktop_session, on_quit_cleanup, resolve_library_dir,
    run_mcp_bridge, shutdown_kept_session, stage_boot_error, take_staged_init,
};
use inkling_app::{
    app_spec, build_native_menu_items, default_init, links, on_link, on_placement, platform, tray,
};
use inkling_core::LibraryPaths;
use inkling_core::logging::{init_file_tracing, init_tracing};
use rune::App;
use std::process::ExitCode;
use std::time::Duration;

/// The backend gets 5 s to stop; the rest is for unpacking an update.
const QUIT_LIMIT: Duration = Duration::from_secs(20);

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

fn main() -> ExitCode {
    if is_rune_headless_invocation() {
        let mut app = App::new(app_spec(default_init))
            .chrome(platform::window_chrome(platform::current_platform()));
        for item in build_native_menu_items() {
            app = app.menu_item(item);
        }
        app.run();
        return ExitCode::SUCCESS;
    }

    // Before anything that writes to standard output, which belongs to the AI app here.
    let mut given = std::env::args_os().skip(1);
    if given.next().is_some_and(|first| first == "--mcp") {
        return run_mcp_bridge(given);
    }

    rune::set_app_id(links::APP_ID);
    rune::url_schemes([inkling_deeplink::DEEPLINK_SCHEME]);
    let args = DesktopArgs::parse();
    // One running app for the person's own library: a later launch hands it its links.
    let own_library = args.library.is_none() && !args.demo;
    if own_library && !rune::single_instance(links::APP_ID) {
        return ExitCode::SUCCESS;
    }
    // After the hand-off above, so a second launch never rotates the running app's log.
    if args.demo {
        init_tracing(false);
    } else {
        let library = resolve_library_dir(args.library.clone());
        init_file_tracing(&LibraryPaths::new(library).logs_dir());
    }

    let session = match boot_desktop_session(&args) {
        Ok(session) => Some(session),
        Err(err) => {
            stage_boot_error(format!("Failed to open local library: {err}"));
            None
        }
    };

    let mut app = App::new(app_spec(take_staged_init))
        .chrome(platform::window_chrome(platform::current_platform()))
        .on_open_url(on_link)
        .on_placement(on_placement)
        .on_close_request(tray::on_close_request)
        .on_quit_cleanup(QUIT_LIMIT, on_quit_cleanup);
    for item in build_native_menu_items() {
        app = app.menu_item(item);
    }
    if let Some(place) = session
        .as_ref()
        .and_then(LiveDesktopSession::window_placement)
    {
        app = app.window_placement(place);
    }
    if let Some(session) = session {
        session.attach_window(app.handle());
        session.keep_for(&app.handle());
    }
    tray::attach(app.handle());
    if own_library {
        links::register(&app.handle());
    }
    app.run();
    shutdown_kept_session();
    ExitCode::SUCCESS
}
