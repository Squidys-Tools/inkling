//! What the bar for picked cards does with them.

use inkling_app::state::{InklingApp, Route};
use inkling_app::{default_init, root_view};
use inkling_protocol::SpaceKind;
use rune::{Env, Runtime};

fn click(rt: &mut Runtime<InklingApp>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0);
    rt.frame(2.0);
}

#[test]
fn picked_cards_go_into_a_pile_and_undo_takes_out_only_those() {
    let mut app = default_init();
    app.navigate(Route::Everything);
    let pile = app
        .library
        .spaces
        .iter()
        .find(|space| space.kind == SpaceKind::Regular)
        .expect("a Pile")
        .id
        .clone();
    let ids: Vec<String> = app
        .current_visible_cards()
        .iter()
        .map(|card| card.id.clone())
        .collect();
    let members = |app: &InklingApp| {
        app.library
            .space_members
            .get(&pile)
            .cloned()
            .unwrap_or_default()
    };
    let before = members(&app);
    for id in &ids {
        app.toggle_select(id);
    }

    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    click(&mut rt, "selection-pile-btn");
    click(&mut rt, &format!("selection-pile-{pile}"));

    assert_eq!(members(&rt.state).len(), ids.len());
    rt.state.undo_filing();
    assert_eq!(members(&rt.state), before);
}
