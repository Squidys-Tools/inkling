//! Dragging cards onto Piles, and putting Piles and Trails in order.

use inkling_app::state::InklingApp;
use inkling_app::{on_key, root_view};
use inkling_app_state::demo_library_store;
use inkling_protocol::SpaceKind;
use rune::{Env, Key, KeyEvent, Mods, PointerButton, Runtime};

fn app() -> Runtime<InklingApp> {
    let mut app = InklingApp::new_empty();
    app.library = demo_library_store();
    // The demo library has one Pile, and reordering needs two.
    let pile = app
        .library
        .spaces
        .iter()
        .find(|s| s.kind == SpaceKind::Regular);
    let mut second = pile.expect("a demo Pile").clone();
    "second-pile".clone_into(&mut second.id);
    "Second".clone_into(&mut second.name);
    app.library.spaces.push(second);
    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.on_key = Some(on_key);
    rt.frame(0.0);
    frame(&mut rt);
    rt
}

fn frame(rt: &mut Runtime<InklingApp>) {
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
}

fn of_kind(app: &InklingApp, kind: SpaceKind) -> Vec<String> {
    let spaces = app.library.spaces.iter().filter(|s| s.kind == kind);
    spaces.map(|s| s.id.clone()).collect()
}

fn click(rt: &mut Runtime<InklingApp>, key: &str, button: PointerButton) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
    rt.pointer_move(x, y);
    rt.button_down(x, y, button);
    rt.button_up(x, y, button);
    frame(rt);
}

fn drag(rt: &mut Runtime<InklingApp>, from: &str, to: &str) {
    let (x, y) = rt.find(from).unwrap_or_else(|| panic!("no {from}"));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x + 24.0, y + 24.0);
    frame(rt);
    let (tx, ty) = rt.find(to).unwrap_or_else(|| panic!("no {to}"));
    rt.pointer_move(tx, ty);
    frame(rt);
    rt.pointer_up(tx, ty);
    frame(rt);
}

fn key(key: Key, alt: bool) -> KeyEvent {
    KeyEvent {
        key,
        mods: Mods {
            alt,
            ..Mods::default()
        },
    }
}

#[test]
fn dragging_a_card_onto_a_pile_files_it_and_never_takes_it_out() {
    let mut rt = app();
    let pile = of_kind(&rt.state, SpaceKind::Regular)[0].clone();
    let card = rt
        .state
        .library
        .cards
        .iter()
        .find(|c| !rt.state.all_in_pile(&pile, std::slice::from_ref(&c.id)))
        .map(|c| c.id.clone())
        .expect("a card outside the Pile");

    for _ in 0..2 {
        drag(
            &mut rt,
            &format!("card-{card}"),
            &format!("nav-space-{pile}"),
        );
        assert!(rt.state.all_in_pile(&pile, std::slice::from_ref(&card)));
    }
    assert!(rt.state.drop_row.is_none(), "the highlight clears");
    assert_eq!(rt.state.modal, None, "a drag does not also open the card");
}

#[test]
fn rows_move_by_drag_by_menu_and_by_keyboard_within_their_kind() {
    let mut rt = app();
    let piles = of_kind(&rt.state, SpaceKind::Regular);
    let trails = of_kind(&rt.state, SpaceKind::Smart);
    let (first, second) = (piles[0].clone(), piles[1].clone());
    let row = |id: &str| format!("nav-space-{id}");

    drag(&mut rt, &row(&second), &row(&first));
    assert_eq!(of_kind(&rt.state, SpaceKind::Regular)[0], second);

    drag(&mut rt, &row(&first), &row(&trails[0]));
    assert_eq!(
        of_kind(&rt.state, SpaceKind::Smart),
        trails,
        "a Pile does not land among the Trails"
    );

    click(&mut rt, &row(&first), PointerButton::Secondary);
    assert!(rt.find("space-menu-up").is_some());
    click(&mut rt, "space-menu-up", PointerButton::Primary);
    assert_eq!(of_kind(&rt.state, SpaceKind::Regular)[0], first);
    assert!(rt.state.space_menu.is_none());

    // A click opens the Pile and leaves its row focused, so the keys go to it.
    click(&mut rt, &row(&first), PointerButton::Primary);
    rt.key(key(Key::Down, true));
    frame(&mut rt);
    assert_eq!(of_kind(&rt.state, SpaceKind::Regular)[1], first);
    rt.key(key(Key::Up, true));
    frame(&mut rt);
    assert_eq!(of_kind(&rt.state, SpaceKind::Regular)[0], first);
}
