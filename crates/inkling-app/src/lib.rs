//! Thin binary & `AppSpec` composition root for Inkling's native Anomaly Rune desktop app.

#![forbid(unsafe_code)]

pub mod scenes;

pub use inkling_app_state::{
    CaptureTab, CardSize, InklingApp, KindFilter, LibraryStore, ModalKind, Route, SettingsTab,
    backend, platform, state,
};
pub use inkling_views_shell::{
    MENU_DESCRIPTORS, MenuDescriptor, build_native_menu_items, root_view,
};

use rune::{AppSpec, Key, KeyEvent, Tx};
use rune_kit::shell;

/// Global keyboard shortcut handler for Inkling (platform-aware `Cmd` on macOS, `Ctrl` on Windows/Linux).
pub fn on_key(s: &mut InklingApp, ev: &KeyEvent, _: &mut Tx) -> bool {
    if ev.key == Key::Escape {
        if s.modal.is_some() {
            s.close_modal();
            return true;
        }
        if !s.library.selected_ids.is_empty() {
            s.clear_selection();
            return true;
        }
        if matches!(s.route, Route::Item(_)) {
            s.close_item();
            return true;
        }
        if !s.search.text.is_empty() {
            s.clear_search();
            return true;
        }
    }

    if shell::is_sidebar_toggle(ev) {
        s.sidebar.toggle();
        return true;
    }
    if ev.is_command('i') && ev.mods.alt {
        s.inspector.toggle();
        return true;
    }
    if ev.is_command('k') {
        s.focus_search();
        return true;
    }
    if ev.is_command('n') {
        s.open_capture(CaptureTab::Note);
        return true;
    }
    if ev.is_command('q') && ev.mods.shift {
        s.open_capture(CaptureTab::Quote);
        return true;
    }
    if ev.is_command('l') {
        s.open_capture(CaptureTab::Url);
        return true;
    }
    if ev.is_command(',') {
        s.open_settings(SettingsTab::General);
        return true;
    }
    if ev.is_command('/') {
        s.open_modal(ModalKind::Shortcuts);
        return true;
    }
    if ev.is_command('1') {
        s.navigate(Route::Everything);
        return true;
    }
    if ev.is_command('2') {
        s.navigate(Route::Shuffle);
        return true;
    }
    if ev.is_command('9') {
        s.navigate(Route::Trash);
        return true;
    }
    if ev.is_command('=') || ev.is_command('+') {
        s.step_card_size(1);
        return true;
    }
    if ev.is_command('-') {
        s.step_card_size(-1);
        return true;
    }
    if ev.is_command('0') {
        s.reset_card_size();
        return true;
    }
    false
}

/// Default initial app state seeded with the curated demo library when no DB is attached yet.
#[must_use]
pub fn default_init() -> InklingApp {
    let mut app = InklingApp::new_empty();
    app.library = backend::demo_library_store();
    app
}

/// Builds the complete [`AppSpec<InklingApp>`] used by both the desktop binary and `inkling-qa`.
#[must_use]
pub fn app_spec(init: fn() -> InklingApp) -> AppSpec<InklingApp> {
    AppSpec {
        min_size: Some((720.0, 520.0)),
        scenes: scenes::SCENES,
        on_key: Some(on_key),
        ..AppSpec::new("Inkling", (1440.0, 900.0), init, root_view)
    }
}
