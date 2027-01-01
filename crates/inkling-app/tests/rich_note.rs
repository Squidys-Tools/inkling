//! A note is written as the page it reads as, and kept as Markdown.

use inkling_app::state::InklingApp;
use inkling_app::{Route, root_view};
use inkling_app_state::demo_library_store;
use rune::{Env, Key, KeyEvent, Mods, Runtime};

/// The note editor open on a note that says `body`, with the caret at its end.
fn writing(body: &str) -> Runtime<InklingApp> {
    let mut app = InklingApp::new_empty();
    app.library = demo_library_store();
    let mut card = app.library.visible_cards(false, None, "")[0].clone();
    "note".clone_into(&mut card.kind);
    card.has_article_content = false;
    card.thumbnail_path = None;
    card.local_asset_path = None;
    let id = card.id.clone();
    app.library.articles.remove(&id);
    app.library.cards = vec![card];
    app.library.bodies.insert(id.clone(), body.to_owned());
    app.open_item(&id);
    app.reader_mode = false;
    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    let (x, y) = rt.find("detail-body-editor").expect("the editor");
    rt.pointer_move(x, y);
    rt.button_down(x, y, rune::PointerButton::Primary);
    rt.button_up(x, y, rune::PointerButton::Primary);
    rt.frame(2.0 / 60.0);
    press(
        &mut rt,
        Key::End,
        Mods {
            cmd: true,
            ctrl: true,
            ..Mods::default()
        },
    );
    rt
}

fn press(rt: &mut Runtime<InklingApp>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
}

fn type_in(rt: &mut Runtime<InklingApp>, words: &str) {
    for ch in words.chars() {
        let key = if ch == '\n' {
            Key::Enter
        } else {
            Key::Text(ch.to_string())
        };
        press(rt, key, Mods::default());
    }
}

#[test]
fn a_note_is_written_formatted_and_kept_as_markdown() {
    let mut rt = writing("# Joinery\n\nTung **oil**");
    let shown = rt.state.rich_note().expect("formatted").edit.text.clone();
    assert_eq!(shown, "Joinery\n\nTung oil");

    type_in(&mut rt, "\n- sand\nwax\n\n## Next");
    assert_eq!(
        rt.state.detail_body.text,
        "# Joinery\n\nTung **oil**\n- sand\n- wax\n## Next"
    );
    assert!(rt.state.detail_dirty);

    rt.state.navigate(Route::Everything);
    let kept = rt
        .state
        .library
        .bodies
        .values()
        .any(|body| body.ends_with("- wax\n## Next"));
    assert!(kept, "{:?}", rt.state.library.bodies);
}

#[test]
fn undoing_a_shortcut_brings_back_what_was_typed() {
    let mut rt = writing("");
    type_in(&mut rt, "- ");
    assert_eq!(rt.state.detail_body.text, "- ");
    assert_eq!(rt.state.rich_note().expect("formatted").edit.text, "");

    let undo = Mods {
        cmd: true,
        ..Mods::default()
    };
    press(&mut rt, Key::Text("z".to_owned()), undo);
    press(&mut rt, Key::Text("z".to_owned()), undo);
    assert_eq!(rt.state.rich_note().expect("formatted").edit.text, "- ");
}

#[test]
fn a_note_it_would_rewrite_is_edited_as_it_was_written() {
    let body = "![a weir](weir.png)\n\n```rust\nfn low() {}\n```\n";
    let mut rt = writing(body);
    assert!(rt.state.rich_note().is_none());
    type_in(&mut rt, "**x**");
    assert_eq!(rt.state.detail_body.text, format!("{body}**x**"));
}
