//! Global keyboard shortcut handler shared by the desktop app and browser WASM demo.

use inkling_app_state::{
    CaptureTab, GridMove, InklingApp, ModalKind, Route, SettingsTab, matching_commands, pdf_path,
};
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
    if handle_preview_keys(s, ev) {
        return true;
    }
    if handle_detail_navigation(s, ev, tx) {
        return true;
    }
    if handle_library_keys(s, ev, tx) {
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
    if matches!(s.route, Route::Shuffle) && !s.search_focused {
        if s.pile_picker_open {
            s.pile_picker_open = false;
        } else {
            s.finish_shuffle();
        }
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
    if ev.is_command('s') && ev.mods.shift {
        s.start_shuffle(None);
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
/// Left and Right step through the list underneath, outside a text field and with no PDF
/// open; `Cmd+[` / `Cmd+]` always do, and bare `[` / `]` in read-only Reader Mode, so typing
/// Markdown never moves off the editor. `Alt+Left` / `Alt+Right` go back and forward through
/// the items opened.
fn handle_detail_navigation(s: &mut InklingApp, ev: &KeyEvent, tx: &Tx) -> bool {
    let Route::Item(ref current_id) = s.route else {
        return false;
    };
    if s.modal.is_some() {
        return false;
    }
    let arrow = matches!(ev.key, Key::Left | Key::Right) && !s.search_focused && !tx.text_focused();
    if arrow && ev.mods.alt && !ev.mods.cmd && !ev.mods.ctrl {
        if ev.key == Key::Left {
            s.view_back();
        } else {
            s.view_forward();
        }
        return true;
    }
    let bare = !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt;
    let steps = arrow
        && bare
        && !ev.mods.shift
        && s.library
            .card_by_id(current_id)
            .is_none_or(|card| pdf_path(card).is_none());
    let bare_reader_key =
        |target: &str| s.reader_mode && bare && matches!(&ev.key, Key::Text(ch) if ch == target);
    let go_prev = ev.is_command('[') || bare_reader_key("[") || (steps && ev.key == Key::Left);
    let go_next = ev.is_command(']') || bare_reader_key("]") || (steps && ev.key == Key::Right);
    if !go_prev && !go_next {
        return false;
    }
    let (prev_id, next_id) = s.adjacent_item_ids(current_id);
    if go_prev && let Some(pid) = prev_id {
        s.step_item(pid);
        return true;
    }
    if go_next && let Some(nid) = next_id {
        s.step_item(nid);
        return true;
    }
    false
}

/// Left and Right step through the grid under an open quick preview, Enter opens what it
/// shows and Space closes it.
fn handle_preview_keys(s: &mut InklingApp, ev: &KeyEvent) -> bool {
    let Some(ModalKind::QuickPreview(shown)) = &s.modal else {
        return false;
    };
    if ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
        return false;
    }
    match &ev.key {
        Key::Left => s.step_quick_preview(-1),
        Key::Right => s.step_quick_preview(1),
        Key::Enter => {
            let id = shown.clone();
            s.open_item(id);
        }
        Key::Text(ch) if ch == " " => s.close_modal(),
        _ => return false,
    }
    true
}

/// Delete and Select All, where no text field would take the key.
fn handle_library_keys(s: &mut InklingApp, ev: &KeyEvent, tx: &Tx) -> bool {
    if s.modal.is_some() || s.search_focused || tx.text_focused() {
        return false;
    }
    let on_grid = matches!(s.route, Route::Everything | Route::Space(_) | Route::Trash);
    if on_grid && ev.is_command('a') {
        s.select_all_visible();
        return true;
    }
    if !matches!(ev.key, Key::Delete | Key::Backspace) || ev.mods.alt || ev.mods.shift {
        return false;
    }
    // Command+Backspace is how a Mac moves a file to the Trash; no other chord does.
    let mac_chord = cfg!(target_os = "macos") && ev.key == Key::Backspace && !ev.mods.ctrl;
    if (ev.mods.cmd || ev.mods.ctrl) && !mac_chord {
        return false;
    }
    let ids = match &s.route {
        Route::Item(id) => vec![id.clone()],
        Route::Everything | Route::Space(_) if !s.library.selected_ids.is_empty() => {
            s.library.selected_ids.iter().cloned().collect()
        }
        Route::Everything | Route::Space(_) => focused_card(s, tx).into_iter().collect(),
        _ => Vec::new(),
    };
    let ids: Vec<String> = ids
        .into_iter()
        .filter(|id| s.library.card_by_id(id).is_some_and(|card| !card.archived))
        .collect();
    if ids.is_empty() {
        return false;
    }
    s.set_items_archived(&ids, true);
    true
}

/// The card with the keyboard: the one tabbed to, or the one the arrows are on.
fn focused_card(s: &InklingApp, tx: &Tx) -> Option<String> {
    let tabbed = tx
        .focused()
        .and_then(|key| key.strip_prefix("card-"))
        .filter(|id| s.library.card_by_id(id).is_some());
    tabbed.map(str::to_owned).or_else(|| s.focused_card_id())
}

fn handle_shuffle_keys(s: &mut InklingApp, ev: &KeyEvent, tx: &Tx) -> bool {
    if !matches!(s.route, Route::Shuffle)
        || s.modal.is_some()
        || s.pile_picker_open
        || s.search_focused
        || tx.text_focused()
        || ev.mods.cmd
        || ev.mods.ctrl
        || ev.mods.alt
    {
        return false;
    }
    let letter = match &ev.key {
        Key::Text(text) => text.to_lowercase(),
        _ => String::new(),
    };
    match &ev.key {
        Key::Right => s.step_shuffle(1),
        Key::Left => s.step_shuffle(-1),
        Key::Delete | Key::Backspace => s.trash_shuffle_card(),
        Key::Enter => {
            let Some(id) = s.shuffle_card().map(|card| card.id.clone()) else {
                return false;
            };
            s.open_item(id);
        }
        _ if letter == "k" => s.step_shuffle(1),
        _ if letter == "a" => s.trash_shuffle_card(),
        _ if letter == "s" => s.pile_picker_open = s.shuffle_card().is_some(),
        _ => return false,
    }
    true
}

fn handle_grid_keys(s: &mut InklingApp, ev: &KeyEvent, tx: &mut Tx) -> bool {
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
    let step = match &ev.key {
        Key::Right => GridMove::Right,
        Key::Left => GridMove::Left,
        Key::Down => GridMove::Down,
        Key::Up => GridMove::Up,
        Key::Home => GridMove::First,
        Key::End => GridMove::Last,
        Key::Enter => return s.open_focused_card(),
        Key::Text(ch) if ch == " " => return s.toggle_quick_preview_focused(),
        _ => return false,
    };
    let from = focused_card(s, tx);
    let Some(to) = s.move_card_focus(from.as_deref(), step) else {
        return true;
    };
    // Shift picks from where it started to where it has got to, as Shift-click does.
    if ev.mods.shift {
        let anchored = s
            .pick_anchor
            .as_ref()
            .is_some_and(|anchor| s.library.selected_ids.contains(anchor));
        if !anchored {
            let start = from.as_deref().unwrap_or(&to);
            if !s.library.selected_ids.contains(start) {
                s.toggle_select(start);
            }
            s.pick_anchor = Some(start.to_owned());
        }
        s.select_through(&to);
    }
    let key = format!("card-{to}");
    tx.focus(key.clone(), true);
    tx.scroll_into_view(key);
    true
}
