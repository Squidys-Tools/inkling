//! Thin binary & `AppSpec` composition root for Inkling's native Anomaly Rune desktop app.

#![forbid(unsafe_code)]

pub mod host;
mod live;
pub mod scenes;
mod screen;

pub use inkling_app_state::{
    CaptureTab, CardSize, InklingApp, KindFilter, LibraryStore, ModalKind, Route, SettingsTab,
    backend, platform, state,
};
pub use inkling_views_shell::{
    MENU_DESCRIPTORS, MenuDescriptor, build_native_menu_items, root_view,
};

use rune::{AppSpec, Key, KeyEvent, Tx, Waker};
use rune_kit::shell;

/// Global keyboard shortcut handler for Inkling (platform-aware `Cmd` on macOS, `Ctrl` on Windows/Linux).
#[allow(clippy::too_many_lines)]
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
    if ev.is_command('p') && ev.mods.shift {
        s.open_command_mode();
        return true;
    }
    if ev.is_command('k') {
        s.focus_search();
        return true;
    }
    if ev.is_command('s') && matches!(s.route, Route::Item(_)) {
        s.save_active_detail();
        return true;
    }
    if ev.is_command('n') && ev.mods.shift {
        s.create_untitled_note_and_open();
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

    // Previous / Next item navigation in Item Detail when no modal owns focus.
    if let Route::Item(ref current_id) = s.route
        && s.modal.is_none()
        && !ev.mods.cmd
        && !ev.mods.ctrl
        && !ev.mods.alt
        && let Key::Text(ch) = &ev.key
    {
        let (prev_id, next_id) = s.adjacent_item_ids(current_id);
        if ch == "["
            && let Some(pid) = prev_id
        {
            s.open_item(pid);
            return true;
        }
        if ch == "]"
            && let Some(nid) = next_id
        {
            s.open_item(nid);
            return true;
        }
    }

    // Grid keyboard navigation when no modal or text input owns focus.
    let on_grid = matches!(s.route, Route::Everything | Route::Space(_) | Route::Trash);
    if on_grid
        && s.modal.is_none()
        && !s.search_focused
        && !ev.mods.cmd
        && !ev.mods.ctrl
        && !ev.mods.alt
    {
        match &ev.key {
            Key::Right | Key::Down => {
                s.move_card_focus(1);
                return true;
            }
            Key::Left | Key::Up => {
                s.move_card_focus(-1);
                return true;
            }
            Key::Enter => {
                return s.open_focused_card();
            }
            Key::Text(ch) if ch == " " => {
                return s.toggle_quick_preview_focused();
            }
            _ => {}
        }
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

fn connect_feed(s: &mut InklingApp, waker: Waker) {
    if let Some(feed) = &s.feed {
        feed.set_waker(waker);
    }
}

fn apply_backend_changes(s: &mut InklingApp, _: f64, tx: &mut Tx) -> bool {
    let asked = s.pairing_request.clone();
    let changed = s.apply_backend_events();
    // The person just pressed Connect in the browser; bring the question to them.
    if s.pairing_request.is_some() && s.pairing_request != asked {
        tx.focus_window("main");
    }
    changed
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
