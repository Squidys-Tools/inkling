//! Shuffle: a random run of up to twenty, its keys, and its ends.

use std::collections::HashSet;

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

fn press(rt: &mut Runtime<InklingApp>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
}

fn letter(rt: &mut Runtime<InklingApp>, letter: &str) {
    press(rt, Key::Text(letter.into()));
}

#[test]
fn a_run_draws_each_item_once_and_ends_on_a_closing_card() {
    let mut app = default_init();
    let active = app.library.active_count();
    app.navigate(Route::Shuffle);
    let drawn: HashSet<_> = app.shuffle.ids.iter().cloned().collect();
    assert_eq!(drawn.len(), app.shuffle.ids.len());
    assert_eq!(drawn.len(), active.min(20));

    let mut rt = window(app);
    let run = rt.state.shuffle.ids.len();
    press(&mut rt, Key::Left);
    assert_eq!(rt.state.library.shuffle_index, 0, "no wrapping");
    letter(&mut rt, "k");
    press(&mut rt, Key::Left);
    for _ in 0..=run {
        press(&mut rt, Key::Right);
    }
    assert_eq!(rt.state.library.shuffle_index, run);
    assert!(rt.find("shuffle-done-card").is_some());

    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.route, Route::Everything);
}

#[test]
fn trashing_goes_on_and_undo_or_restore_brings_the_item_back() {
    let mut app = default_init();
    app.navigate(Route::Shuffle);
    let first = app.shuffle.ids[0].clone();
    let mut rt = window(app);

    letter(&mut rt, "a");
    assert!(rt.state.library.card_by_id(&first).expect("kept").archived);
    assert_eq!(rt.state.library.shuffle_index, 1);

    press(&mut rt, Key::Left);
    assert!(rt.find("shuffle-restore-btn").is_some());
    rt.state.undo_trash();
    assert!(!rt.state.library.card_by_id(&first).expect("kept").archived);
}

#[test]
fn opening_an_item_and_closing_it_returns_to_the_same_place() {
    let mut app = default_init();
    app.navigate(Route::Shuffle);
    let mut rt = window(app);
    press(&mut rt, Key::Right);
    let ids = rt.state.shuffle.ids.clone();
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.route, Route::Item(ids[1].clone()));
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.route, Route::Shuffle);
    assert_eq!(rt.state.shuffle.ids, ids);
    assert_eq!(rt.state.library.shuffle_index, 1);
}

#[test]
fn a_pile_is_shuffled_by_itself_filed_from_and_done_goes_back() {
    let mut app = default_init();
    let pile = "space-design".to_owned();
    app.navigate(Route::Space(pile.clone()));
    let members: HashSet<_> = app
        .current_visible_cards()
        .iter()
        .map(|card| card.id.clone())
        .collect();
    app.start_shuffle(Some(pile.clone()));
    assert_eq!(
        app.shuffle.ids.iter().cloned().collect::<HashSet<_>>(),
        members
    );
    let first = app.shuffle.ids[0].clone();

    let mut rt = window(app);
    letter(&mut rt, "s");
    let row = format!("shuffle-pile-{pile}");
    let (x, y) = rt.find(&row).expect("the Pile's row");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0);
    assert!(!rt.state.library.space_members[&pile].contains(&first));

    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.route, Route::Space(pile));
}
