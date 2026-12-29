//! Right-clicking a card opens its menu, and the menu files it in a Pile.

use inkling_app::state::InklingApp;
use inkling_app::{on_key, root_view};
use inkling_app_state::demo_library_store;
use inkling_protocol::SpaceKind;
use rune::{Env, Key, KeyEvent, Mods, PointerButton, Runtime};

#[test]
fn a_card_menu_files_the_card_and_closes_on_escape() {
    let mut app = InklingApp::new_empty();
    app.library = demo_library_store();
    let card = app.library.visible_cards(false, None, "")[0].id.clone();
    let pile = app
        .library
        .spaces
        .iter()
        .find(|space| space.kind == SpaceKind::Regular)
        .expect("a demo Pile")
        .id
        .clone();
    let was_filed = app.all_in_pile(&pile, std::slice::from_ref(&card));

    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.on_key = Some(on_key);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);

    let right_click = |rt: &mut Runtime<InklingApp>| {
        let (x, y) = rt.find(&format!("card-{card}")).expect("the card");
        rt.pointer_move(x, y);
        rt.button_down(x, y, PointerButton::Secondary);
        rt.button_up(x, y, PointerButton::Secondary);
        rt.frame(1.0 / 60.0);
        rt.frame(1.0 / 60.0);
    };

    right_click(&mut rt);
    assert!(rt.state.card_menu.is_some());
    let escape = KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    };
    rt.key(escape);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.card_menu.is_none(), "Escape closes the menu");

    right_click(&mut rt);
    let (x, y) = rt
        .find(&format!("card-menu-pile-{pile}"))
        .expect("the Pile in the menu");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);

    assert!(rt.state.card_menu.is_none());
    assert_ne!(
        rt.state.all_in_pile(&pile, std::slice::from_ref(&card)),
        was_filed
    );
}
