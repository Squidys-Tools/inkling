//! Global keyboard shortcut handler shared by the desktop app and browser WASM demo.

use inkling_app_state::{CaptureTab, InklingApp, ModalKind, Route, SettingsTab, matching_commands};
use rune::{Key, KeyEvent, Tx};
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
        && let Some(top) = matching_commands(&s.search.text).first()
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
    // On an open PDF these zoom its pages, not the cards.
    if matches!(s.route, Route::Item(_)) {
        let steps = if ev.is_command('=') || ev.is_command('+') {
            Some(1)
        } else if ev.is_command('-') {
            Some(-1)
        } else {
            ev.is_command('0').then_some(0)
        };
        if steps.is_some_and(|steps| s.pdf.zoom_by(steps)) {
            return true;
        }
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
