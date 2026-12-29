//! Delete, Select All and the arrows that step through items.

use inkling_app::state::{InklingApp, Route};
use inkling_app::{default_init, on_key, root_view};
use rune::{Env, Key, KeyEvent, Mods, Runtime};

fn window(app: InklingApp) -> Runtime<InklingApp> {
    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.on_key = Some(on_key);
    rt.frame(0.0);
    rt
}

fn press(rt: &mut Runtime<InklingApp>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(1.0 / 60.0);
}

fn open(rt: &Runtime<InklingApp>) -> String {
    match &rt.state.route {
        Route::Item(id) => id.clone(),
        other => panic!("no item open: {other:?}"),
    }
}

fn shown(app: &InklingApp) -> Vec<String> {
    app.current_visible_cards()
        .iter()
        .map(|card| card.id.clone())
        .collect()
}

#[test]
fn delete_moves_the_focused_card_to_the_trash_and_undo_brings_it_back() {
    let mut app = default_init();
    app.navigate(Route::Everything);
    let first = shown(&app)[0].clone();
    let before = app.library.trash_count();
    let mut rt = window(app);

    press(&mut rt, Key::Delete, Mods::default());
    assert_eq!(
        rt.state.library.trash_count(),
        before,
        "nothing has the keyboard"
    );

    press(&mut rt, Key::Right, Mods::default());
    press(&mut rt, Key::Delete, Mods::default());
    assert!(rt.state.library.card_by_id(&first).expect("kept").archived);

    rt.state.undo_trash();
    assert!(!rt.state.library.card_by_id(&first).expect("kept").archived);
}

#[test]
fn select_all_then_backspace_trashes_everything_shown() {
    let mut app = default_init();
    app.navigate(Route::Everything);
    let all = shown(&app).len();
    let before = app.library.trash_count();
    let mut rt = window(app);
    let command = Mods {
        cmd: true,
        ..Mods::default()
    };

    press(&mut rt, Key::Command('a'), command);
    assert_eq!(rt.state.library.selected_ids.len(), all);

    press(&mut rt, Key::Backspace, Mods::default());
    assert_eq!(rt.state.library.trash_count(), before + all);
    assert_eq!(
        rt.state.toast.as_ref().map(|toast| toast.restorable.len()),
        Some(all)
    );
}

#[test]
fn arrows_step_between_items_and_alt_arrows_go_back_and_forward() {
    let mut app = default_init();
    app.navigate(Route::Everything);
    let ids = shown(&app);
    let kind = |app: &InklingApp, id: &str| app.library.card_by_id(id).expect("card").kind.clone();
    let start = ids
        .windows(3)
        .position(|three| three.iter().all(|id| kind(&app, id) != "pdf"))
        .expect("three in a row");
    let [first, second, third] = [0, 1, 2].map(|n| ids[start + n].clone());
    app.open_item(first.clone());
    let mut rt = window(app);
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };

    press(&mut rt, Key::Right, Mods::default());
    assert_eq!(open(&rt), second);
    press(&mut rt, Key::Left, Mods::default());
    assert_eq!(open(&rt), first);

    // Opening one item from another is what back returns from.
    rt.state.open_item(third.clone());
    press(&mut rt, Key::Left, alt);
    assert_eq!(open(&rt), first);
    press(&mut rt, Key::Right, alt);
    assert_eq!(open(&rt), third);
    press(&mut rt, Key::Left, alt);
    press(&mut rt, Key::Left, alt);
    assert_eq!(rt.state.route, Route::Everything);
}
