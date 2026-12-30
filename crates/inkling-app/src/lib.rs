//! Thin binary & `AppSpec` composition root for Inkling's native Anomaly Rune desktop app.

#![forbid(unsafe_code)]

mod folders;
pub mod host;
pub mod links;
mod live;
pub mod scenes;
mod screen;
pub mod tray;

use std::sync::Arc;
use std::time::Instant;

pub use inkling_app_state::{
    CaptureTab, CardSize, InklingApp, KindFilter, LibraryStore, ModalKind, Route, SettingsTab,
    backend, platform, state,
};
pub use inkling_views_shell::{
    MENU_DESCRIPTORS, MenuDescriptor, build_native_menu_items, on_key, root_view,
};

use rune::{AppSpec, Tx, Waker, WindowPlacement};

/// Default initial app state seeded with the curated demo library when no DB is attached yet.
#[must_use]
pub fn default_init() -> InklingApp {
    let mut app = InklingApp::new_empty();
    app.library = backend::demo_library_store();
    app
}

/// A link the system handed the app: at launch, or while it was running.
pub fn on_link(app: &mut InklingApp, url: &str, tx: &mut Tx) {
    app.open_link(url);
    tray::show_window();
    tx.focus_window("main");
}

fn connect_feed(s: &mut InklingApp, waker: Waker) {
    s.pictures.start(Arc::clone(&waker));
    s.pdf.start(Arc::clone(&waker));
    s.video.start(Arc::clone(&waker));
    host::set_waker(Arc::clone(&waker));
    if let Some(feed) = &s.feed {
        feed.set_waker(waker);
    }
}

fn apply_backend_changes(s: &mut InklingApp, now: f64, tx: &mut Tx) -> bool {
    let asked = s.pairing_request.clone();
    s.sync_screenshot_import();
    let mut changed =
        s.apply_backend_events() | s.sync_library() | s.pdf.poll() | s.pictures.poll();
    if s.video.playing() {
        // The player draws its own frames; the time and scrubber beside it are the view's.
        tx.wake_after(std::time::Duration::from_millis(250));
        changed = true;
    }
    // The blot repaints itself, so this is no reason to rebuild the view.
    if let Some(wait) = s.animate_blot(now) {
        tx.wake_after(wait);
    }
    if let Some(wait) = s.save_window_if_settled(Instant::now()) {
        tx.wake_after(wait);
    }
    if let Some(wait) = s.save_note_if_settled(Instant::now()) {
        tx.wake_after(wait);
    }
    // The person just pressed Connect in the browser; bring the question to them.
    if s.pairing_request.is_some() && s.pairing_request != asked {
        tray::show_window();
        tx.focus_window("main");
    }
    tray::tidy(s);
    changed
}

/// Remembers where the window is, to open it there next time. Wayland never says.
pub fn on_placement(s: &mut InklingApp, place: WindowPlacement, tx: &mut Tx) -> bool {
    if let Some(wait) = s.window_placed(place, Instant::now()) {
        tx.wake_after(wait);
    }
    false
}

/// Builds the complete [`AppSpec<InklingApp>`] used by both the desktop binary and `inkling-qa`.
#[must_use]
pub fn app_spec(init: fn() -> InklingApp) -> AppSpec<InklingApp> {
    AppSpec {
        min_size: Some((720.0, 520.0)),
        scenes: scenes::SCENES,
        on_key: Some(on_key),
        setup: Some(connect_feed),
        poll: Some(apply_backend_changes),
        ..AppSpec::new("Inkling", (1440.0, 900.0), init, root_view)
    }
}
