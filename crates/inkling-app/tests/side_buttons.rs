//! A mouse's side buttons step back and forward through the items opened.

use inkling_app::state::InklingApp;
use inkling_app::{Route, root_view};
use inkling_app_state::demo_library_store;
use rune::{Env, PointerButton, Runtime};

fn press(rt: &mut Runtime<InklingApp>, button: PointerButton) {
    rt.pointer_move(700.0, 450.0);
    rt.button_down(700.0, 450.0, button);
    rt.button_up(700.0, 450.0, button);
    rt.frame(1.0 / 60.0);
}

#[test]
fn back_and_forward_step_through_opened_items() {
    let mut app = InklingApp::new_empty();
    app.library = demo_library_store();
    let ids: Vec<String> = app
        .library
        .visible_cards(false, None, "")
        .iter()
        .take(2)
        .map(|card| card.id.clone())
        .collect();
    app.open_item(&ids[0]);
    app.open_item(&ids[1]);
    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);

    press(&mut rt, PointerButton::Back);
    assert_eq!(rt.state.route, Route::Item(ids[0].clone()));
    press(&mut rt, PointerButton::Forward);
    assert_eq!(rt.state.route, Route::Item(ids[1].clone()));
    press(&mut rt, PointerButton::Back);
    press(&mut rt, PointerButton::Back);
    assert_eq!(rt.state.route, Route::Everything);
}
