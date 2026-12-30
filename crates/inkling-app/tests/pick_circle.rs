//! The circle that picks a card, and sizing cards with the wheel or a pinch.

use inkling_app::state::{CardSize, InklingApp};
use inkling_app::{default_init, root_view};
use rune::{Env, PointerButton, Runtime};

fn window(app: InklingApp) -> Runtime<InklingApp> {
    let env = Env {
        system_dark: true,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    rt
}

#[test]
fn a_hovered_card_offers_the_circle_and_it_picks_without_opening() {
    let app = default_init();
    let card = app.current_visible_cards()[0].id.clone();
    let mut rt = window(app);

    let (x, y) = rt.find(&format!("card-{card}")).expect("the card");
    rt.pointer_move(x, y);
    rt.frame(1.0 / 60.0);
    let circle = format!("card-select-{card}");
    for _ in 0..2 {
        let (x, y) = rt.find(&circle).expect("the circle");
        rt.pointer_move(x, y);
        rt.button_down(x, y, PointerButton::Primary);
        rt.button_up(x, y, PointerButton::Primary);
        rt.frame(1.0 / 60.0);
        rt.frame(1.0 / 60.0);
        assert!(!matches!(
            rt.state.route,
            inkling_app::state::Route::Item(_)
        ));
        if rt.state.library.selected_ids.is_empty() {
            break;
        }
        assert!(rt.state.library.selected_ids.contains(&card));
    }
    assert!(
        rt.state.library.selected_ids.is_empty(),
        "again puts it back"
    );
}

#[test]
fn a_wheel_notch_is_one_size_and_a_pinch_takes_a_quarter() {
    let mut app = default_init();
    assert_eq!(app.library.card_size, CardSize::Medium);
    app.magnify_cards(Some(1.0), 0.2, false);
    assert_eq!(app.library.card_size, CardSize::Large);
    app.magnify_cards(Some(-1.0), -0.17, false);
    assert_eq!(app.library.card_size, CardSize::Medium);

    for _ in 0..4 {
        app.magnify_cards(None, -0.05, false);
    }
    assert_eq!(
        app.library.card_size,
        CardSize::Medium,
        "not far enough yet"
    );
    app.magnify_cards(None, -0.06, false);
    assert_eq!(app.library.card_size, CardSize::Small);
}
