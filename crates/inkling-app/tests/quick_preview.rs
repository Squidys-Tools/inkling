//! The quick preview's picture and keys.

use inkling_app::state::{InklingApp, ModalKind, Route};
use inkling_app::{default_init, on_key, root_view};
use rune::{Env, Key, KeyEvent, Mods, Runtime};

fn press(rt: &mut Runtime<InklingApp>, key: Key) {
    let mods = Mods::default();
    rt.key(KeyEvent { key, mods });
    rt.frame(1.0 / 60.0);
}

fn previewed(rt: &Runtime<InklingApp>) -> String {
    match &rt.state.modal {
        Some(ModalKind::QuickPreview(id)) => id.clone(),
        other => panic!("no preview: {other:?}"),
    }
}

#[test]
fn space_previews_a_card_the_arrows_step_and_enter_opens_it() {
    let mut app = default_init();
    app.navigate(Route::Everything);
    let ids: Vec<String> = app
        .current_visible_cards()
        .iter()
        .map(|card| card.id.clone())
        .collect();
    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.on_key = Some(on_key);
    rt.frame(0.0);
    let space = || Key::Text(" ".to_owned());

    press(&mut rt, Key::Right);
    press(&mut rt, space());
    assert_eq!(previewed(&rt), ids[0]);

    press(&mut rt, Key::Right);
    assert_eq!(previewed(&rt), ids[1]);
    press(&mut rt, Key::Left);
    press(&mut rt, Key::Left);
    assert_eq!(previewed(&rt), ids[0], "stops at the first card");

    press(&mut rt, Key::Right);
    press(&mut rt, space());
    assert!(rt.state.modal.is_none());
    assert_eq!(rt.state.focused_card_id().as_deref(), Some(ids[1].as_str()));

    press(&mut rt, space());
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.route, Route::Item(ids[1].clone()));
    assert!(rt.state.modal.is_none());
}
