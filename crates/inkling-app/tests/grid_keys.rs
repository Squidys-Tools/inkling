//! The arrows move between cards by where they sit, and Shift picks along the way.

use inkling_app::state::{InklingApp, KindFilter, ModalKind, Route};
use inkling_app::{default_init, on_key, root_view};
use rune::{Env, Key, KeyEvent, Mods, Runtime};

fn window() -> Runtime<InklingApp> {
    let mut app = default_init();
    app.navigate(Route::Everything);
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
    // Long enough for a card to be scrolled to.
    for tick in 1_u8..=30 {
        rt.frame(f64::from(tick) / 60.0);
    }
}

fn on(rt: &Runtime<InklingApp>) -> String {
    rt.state.focused_card_id().expect("a card has the keyboard")
}

fn centre(rt: &Runtime<InklingApp>, id: &str) -> (f32, f32) {
    rt.find(&format!("card-{id}")).expect("the card shows")
}

#[test]
fn down_stays_in_the_column_and_right_goes_to_the_next() {
    let mut rt = window();
    press(&mut rt, Key::Right, Mods::default());
    let first = on(&rt);
    let start = centre(&rt, &first);

    press(&mut rt, Key::Down, Mods::default());
    let below = on(&rt);
    assert_ne!(below, first);
    // Scrolling may have moved both, so compare them now.
    assert!((centre(&rt, &below).0 - centre(&rt, &first).0).abs() < 1.0);
    assert!(centre(&rt, &below).1 > centre(&rt, &first).1);

    press(&mut rt, Key::Up, Mods::default());
    assert_eq!(on(&rt), first);
    press(&mut rt, Key::Right, Mods::default());
    assert!(centre(&rt, &on(&rt)).0 > start.0);
    press(&mut rt, Key::Left, Mods::default());
    assert!((centre(&rt, &on(&rt)).0 - start.0).abs() < 1.0);
}

#[test]
fn home_and_end_reach_the_ends_and_bring_them_into_view() {
    let mut rt = window();
    let shown: Vec<String> = rt
        .state
        .current_visible_cards()
        .iter()
        .map(|card| card.id.clone())
        .collect();
    let (first, last) = (shown[0].clone(), shown[shown.len() - 1].clone());

    press(&mut rt, Key::Right, Mods::default());
    press(&mut rt, Key::End, Mods::default());
    assert_eq!(on(&rt), last);
    let y = centre(&rt, &last).1;
    assert!(y > 0.0 && y < 900.0, "the last card is at {y}");

    press(&mut rt, Key::Enter, Mods::default());
    assert!(matches!(&rt.state.route, Route::Item(id) if *id == last));
    rt.state.navigate(Route::Everything);
    rt.frame(1.0);

    press(&mut rt, Key::Home, Mods::default());
    assert_eq!(on(&rt), first);
    press(&mut rt, Key::Text(" ".into()), Mods::default());
    assert!(matches!(&rt.state.modal, Some(ModalKind::QuickPreview(id)) if *id == first));
    press(&mut rt, Key::Text(" ".into()), Mods::default());
    assert!(rt.state.modal.is_none());
    assert!(matches!(rt.state.route, Route::Everything));
    assert_eq!(on(&rt), first);
}

#[test]
fn shift_with_an_arrow_picks_from_where_it_started() {
    let mut rt = window();
    press(&mut rt, Key::Right, Mods::default());
    let first = on(&rt);
    press(&mut rt, Key::Down, Mods::SHIFT);
    let below = on(&rt);
    let picked = &rt.state.library.selected_ids;
    assert!(picked.contains(&first) && picked.contains(&below));
}

#[test]
fn a_new_search_or_filter_starts_with_nothing_picked() {
    let mut rt = window();
    rt.state.select_all_visible();
    assert!(!rt.state.library.selected_ids.is_empty());
    rt.state.set_kind_filter(KindFilter::Note);
    assert!(rt.state.library.selected_ids.is_empty());

    rt.state.select_all_visible();
    rt.state.search = rune::TextEdit::new(">select all");
    rt.state.sync_library();
    assert!(!rt.state.library.selected_ids.is_empty(), "a command");
    rt.state.search = rune::TextEdit::new("paper");
    rt.state.sync_library();
    assert!(rt.state.library.selected_ids.is_empty(), "a search");
}
