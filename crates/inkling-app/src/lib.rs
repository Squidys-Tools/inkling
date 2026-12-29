//! Thin binary & `AppSpec` composition root for Inkling's native Anomaly Rune desktop app.

#![forbid(unsafe_code)]

mod folders;
pub mod host;
pub mod links;
mod live;
pub mod scenes;
mod screen;

use std::sync::Arc;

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
pub fn on_key(s: &mut InklingApp, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Escape && handle_escape_key(s, tx) {
        return true;
    }
    if handle_command_shortcuts(s, ev, tx) {
        return true;
    }
    if handle_detail_navigation(s, ev) {
        return true;
    }
    if handle_shuffle_keys(s, ev, tx) {
        return true;
    }
    handle_grid_keys(s, ev, tx)
}

fn handle_escape_key(s: &mut InklingApp, tx: &mut Tx) -> bool {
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
    if !s.search.text.is_empty() || s.search_focused {
        s.clear_search();
        tx.blur();
        return true;
    }
    false
}

fn handle_command_shortcuts(s: &mut InklingApp, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if shell::is_sidebar_toggle(ev) {
        s.sidebar.toggle();
        return true;
    }
    if ev.is_command('i') && ev.mods.alt {
        s.inspector.toggle();
        return true;
    }
    if ev.is_command('w') {
        if s.modal.is_some() {
            s.close_modal();
            return true;
        }
        if matches!(s.route, Route::Item(_)) {
            s.close_item();
            return true;
        }
    }
    if ev.is_command('p') && ev.mods.shift {
        s.open_command_mode();
        tx.focus("search-input", false);
        return true;
    }
    if ev.key == Key::Enter
        && s.modal.is_none()
        && s.search.text.trim_start().starts_with('>')
        && let Some(top) = inkling_app_state::matching_commands(&s.search.text).first()
    {
        s.execute_command(top.id);
        tx.blur();
        return true;
    }
    if ev.is_command('k') {
        s.focus_search();
        tx.focus("search-input", false);
        return true;
    }
    if ev.is_command('s') && matches!(s.route, Route::Item(_)) {
        s.save_active_detail();
        return true;
    }
    handle_capture_and_nav_shortcuts(s, ev)
}

fn handle_capture_and_nav_shortcuts(s: &mut InklingApp, ev: &KeyEvent) -> bool {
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
    false
}

/// Previous / Next item navigation in Item Detail.
///
/// Always allowed via `Cmd+[` / `Cmd+]`, or bare `[` / `]` only in read-only Reader Mode
/// so typing Markdown links `[title](url)` or checkboxes `- [ ]` never hijacks the editor.
fn handle_detail_navigation(s: &mut InklingApp, ev: &KeyEvent) -> bool {
    let Route::Item(ref current_id) = s.route else {
        return false;
    };
    if s.modal.is_some() {
        return false;
    }
    let bare_reader_key = |target: &str| {
        s.reader_mode
            && !ev.mods.cmd
            && !ev.mods.ctrl
            && !ev.mods.alt
            && matches!(&ev.key, Key::Text(ch) if ch == target)
    };
    let go_prev = ev.is_command('[') || bare_reader_key("[");
    let go_next = ev.is_command(']') || bare_reader_key("]");
    if !go_prev && !go_next {
        return false;
    }
    let (prev_id, next_id) = s.adjacent_item_ids(current_id);
    if go_prev && let Some(pid) = prev_id {
        s.open_item(pid);
        return true;
    }
    if go_next && let Some(nid) = next_id {
        s.open_item(nid);
        return true;
    }
    false
}

fn handle_shuffle_keys(s: &mut InklingApp, ev: &KeyEvent, tx: &Tx) -> bool {
    if !matches!(s.route, Route::Shuffle)
        || s.modal.is_some()
        || s.search_focused
        || tx.text_focused()
        || ev.mods.cmd
        || ev.mods.ctrl
        || ev.mods.alt
    {
        return false;
    }
    match &ev.key {
        Key::Right => {
            s.step_shuffle(1);
            true
        }
        Key::Left => {
            s.step_shuffle(-1);
            true
        }
        Key::Enter => {
            let active: Vec<_> = s
                .library
                .cards
                .iter()
                .filter(|c| !c.archived)
                .map(|c| c.id.clone())
                .collect();
            if let Some(id) = active.get(s.library.shuffle_index % active.len().max(1)) {
                s.open_item(id.clone());
                return true;
            }
            false
        }
        _ => false,
    }
}

fn handle_grid_keys(s: &mut InklingApp, ev: &KeyEvent, tx: &Tx) -> bool {
    let on_grid = matches!(s.route, Route::Everything | Route::Space(_) | Route::Trash);
    if !on_grid
        || s.modal.is_some()
        || s.search_focused
        || tx.text_focused()
        || ev.mods.cmd
        || ev.mods.ctrl
        || ev.mods.alt
    {
        return false;
    }
    match &ev.key {
        Key::Right | Key::Down => {
            s.move_card_focus(1);
            true
        }
        Key::Left | Key::Up => {
            s.move_card_focus(-1);
            true
        }
        Key::Enter => s.open_focused_card(),
        Key::Text(ch) if ch == " " => s.toggle_quick_preview_focused(),
        _ => false,
    }
}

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
    tx.focus_window("main");
}

fn connect_feed(s: &mut InklingApp, waker: Waker) {
    s.pictures.start(Arc::clone(&waker));
    host::set_waker(Arc::clone(&waker));
    if let Some(feed) = &s.feed {
        feed.set_waker(waker);
    }
}

fn apply_backend_changes(s: &mut InklingApp, _: f64, tx: &mut Tx) -> bool {
    let asked = s.pairing_request.clone();
    s.sync_screenshot_import();
    let changed = s.apply_backend_events() | s.sync_library();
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
