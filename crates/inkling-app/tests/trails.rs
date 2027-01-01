//! Trails: keep a search as one, take items out of one, and edit its search where it is shown.

use inkling_app::state::{InklingApp, Route};
use inkling_app::{default_init, on_key, root_view};
use rune::{Env, Key, KeyEvent, Mods, PointerButton, Runtime, TextEdit};

const TRAIL: &str = "space-reading";

fn window(app: InklingApp) -> Runtime<InklingApp> {
    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.on_key = Some(on_key);
    frames(&mut rt);
    rt
}

fn frames(rt: &mut Runtime<InklingApp>) {
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
}

fn click(rt: &mut Runtime<InklingApp>, key: &str, button: PointerButton) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key}"));
    rt.pointer_move(x, y);
    rt.button_down(x, y, button);
    rt.button_up(x, y, button);
    frames(rt);
}

fn press(rt: &mut Runtime<InklingApp>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    frames(rt);
}

fn saved_search(app: &InklingApp) -> Option<&str> {
    app.library
        .space_by_id(TRAIL)
        .and_then(|space| space.query.text.as_deref())
}

#[test]
fn a_search_is_kept_as_a_trail() {
    let mut app = default_init();
    app.search = TextEdit::new("design");
    let mut rt = window(app);

    click(&mut rt, "save-as-trail-btn", PointerButton::Primary);
    assert_eq!(rt.state.new_space.smart_text.text, "design");
    rt.state.new_space.name = TextEdit::new("Design finds");
    rt.state.submit_new_space();
    frames(&mut rt);

    let Route::Space(id) = rt.state.route.clone() else {
        panic!("the new Trail opens: {:?}", rt.state.route);
    };
    let space = rt.state.library.space_by_id(&id).expect("made");
    assert_eq!(space.query.text.as_deref(), Some("design"));
    assert!(
        rt.state.search.text.is_empty(),
        "the search field is left behind"
    );
}

#[test]
fn an_item_is_taken_out_of_a_trail_and_added_back() {
    let mut app = default_init();
    app.navigate(Route::Space(TRAIL.to_owned()));
    let card = app.current_visible_cards()[0].id.clone();
    let mut rt = window(app);
    let shows = |app: &InklingApp| app.current_visible_cards().iter().any(|c| c.id == card);

    click(&mut rt, &format!("card-{card}"), PointerButton::Secondary);
    click(&mut rt, "card-menu-trail-remove", PointerButton::Primary);
    assert!(!shows(&rt.state));
    rt.state.undo_filing();
    assert!(shows(&rt.state), "Undo puts it back");

    // Elsewhere, the card's menu offers to let the Trail have it again.
    let mut app = default_init();
    app.remove_from_trail(TRAIL, std::slice::from_ref(&card));
    let title = app.library.card_by_id(&card).and_then(|c| c.title.clone());
    app.search = TextEdit::new(title.expect("titled"));
    let mut rt = window(app);
    click(&mut rt, &format!("card-{card}"), PointerButton::Secondary);
    click(
        &mut rt,
        &format!("card-menu-trail-add-{TRAIL}"),
        PointerButton::Primary,
    );
    rt.state.navigate(Route::Space(TRAIL.to_owned()));
    assert!(shows(&rt.state));
}

#[test]
fn a_deleted_trail_comes_back_without_what_was_taken_out() {
    let mut app = default_init();
    app.navigate(Route::Space(TRAIL.to_owned()));
    let card = app.current_visible_cards()[0].id.clone();
    app.remove_from_trail(TRAIL, std::slice::from_ref(&card));
    app.delete_space(TRAIL);
    app.undo_delete_space();
    assert!(app.library.excluded_from(TRAIL, &card));
    assert!(app.current_visible_cards().iter().all(|c| c.id != card));
}

#[test]
fn the_search_line_saves_on_enter_and_on_leaving_and_escape_cancels() {
    let mut app = default_init();
    app.navigate(Route::Space(TRAIL.to_owned()));
    let mut rt = window(app);

    click(&mut rt, "space-query-input", PointerButton::Primary);
    rt.state.space_smart_query = TextEdit::new("cedar");
    press(&mut rt, Key::Escape);
    assert_eq!(saved_search(&rt.state), None);
    assert_eq!(rt.state.space_smart_query.text, "");

    click(&mut rt, "space-query-input", PointerButton::Primary);
    rt.state.space_smart_query = TextEdit::new("cedar");
    press(&mut rt, Key::Enter);
    assert_eq!(saved_search(&rt.state), Some("cedar"));

    click(&mut rt, "space-query-input", PointerButton::Primary);
    rt.state.space_smart_query = TextEdit::new("joinery");
    click(&mut rt, "space-rename-input", PointerButton::Primary);
    assert_eq!(saved_search(&rt.state), Some("joinery"));

    click(&mut rt, "space-query-input", PointerButton::Primary);
    rt.state.space_smart_query = TextEdit::new("");
    press(&mut rt, Key::Enter);
    assert_eq!(saved_search(&rt.state), Some("joinery"), "empty keeps it");
    assert_eq!(rt.state.space_smart_query.text, "joinery");

    click(&mut rt, "space-query-input", PointerButton::Primary);
    rt.state.space_smart_query = TextEdit::new("timber");
    click(&mut rt, "nav-space-space-notes", PointerButton::Primary);
    assert_eq!(rt.state.route, Route::Space("space-notes".to_owned()));
    assert_eq!(
        saved_search(&rt.state),
        Some("timber"),
        "going elsewhere saves it"
    );
}
