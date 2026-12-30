//! The add tile: type a note or paste a link into the grid and Enter saves it.

use inkling_app::state::InklingApp;
use inkling_app::{default_init, on_key, root_view};
use rune::{Env, Key, KeyEvent, Mods, PointerButton, Runtime};

fn window() -> Runtime<InklingApp> {
    let env = Env {
        system_dark: true,
        scale: 1.0,
    };
    let mut rt = Runtime::new(default_init(), root_view, (1440.0, 900.0), env);
    rt.on_key = Some(on_key);
    frames(&mut rt);
    rt
}

fn frames(rt: &mut Runtime<InklingApp>) {
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
}

fn press(rt: &mut Runtime<InklingApp>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    frames(rt);
}

fn type_words(rt: &mut Runtime<InklingApp>, words: &str) {
    for ch in words.chars() {
        rt.key(KeyEvent {
            key: Key::Text(ch.to_string()),
            mods: Mods::default(),
        });
    }
    frames(rt);
}

fn focus_tile(rt: &mut Runtime<InklingApp>) {
    let (x, y) = rt.find("add-tile-input").expect("the tile");
    rt.pointer_move(x, y);
    rt.button_down(x, y, PointerButton::Primary);
    rt.button_up(x, y, PointerButton::Primary);
    frames(rt);
}

#[test]
fn typed_words_are_saved_as_a_note_and_a_link_as_a_link() {
    let mut rt = window();
    let before = rt.state.library.active_count();

    focus_tile(&mut rt);
    type_words(&mut rt, "cedar");
    press(&mut rt, Key::Enter, Mods::SHIFT);
    type_words(&mut rt, "oil");
    assert_eq!(
        rt.state.library.active_count(),
        before,
        "Shift+Enter is a line"
    );
    press(&mut rt, Key::Enter, Mods::default());
    assert_eq!(rt.state.library.active_count(), before + 1);
    assert_eq!(rt.state.add_tile.text, "");
    let note = &rt.state.library.cards[0];
    assert_eq!(note.kind, "Note");
    assert_eq!(rt.state.library.bodies[&note.id], "cedar\noil");

    type_words(&mut rt, "https://example.org/joinery");
    press(&mut rt, Key::Enter, Mods::default());
    assert_eq!(
        rt.state.library.cards[0].source_url.as_deref(),
        Some("https://example.org/joinery")
    );
}

#[test]
fn escape_leaves_the_tile_and_keeps_the_words() {
    let mut rt = window();
    let before = rt.state.library.active_count();
    focus_tile(&mut rt);
    type_words(&mut rt, "later");
    press(&mut rt, Key::Escape, Mods::default());
    type_words(&mut rt, "x");
    assert_eq!(rt.state.add_tile.text, "later");
    assert_eq!(rt.state.library.active_count(), before);
}
