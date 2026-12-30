//! The Trash header.

use inkling_app::state::{InklingApp, KindFilter, Route};
use inkling_app::{default_init, root_view};
use rune::{Env, PointerButton, Runtime};

fn shown(app: InklingApp) -> String {
    let env = Env {
        system_dark: true,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    rt.a11y_json()
}

#[test]
fn the_trash_counts_everything_in_it_while_filtered() {
    let mut app = default_init();
    for card in app.library.cards.iter_mut().take(3) {
        card.archived = true;
    }
    let in_trash = app.library.trash_count();
    let first_kind = app.library.cards[0].kind.clone();
    app.navigate(Route::Trash);
    app.library.kind_filter = KindFilter::ALL
        .into_iter()
        .skip(1)
        .find(|filter| {
            filter
                .label()
                .to_lowercase()
                .starts_with(&first_kind.to_lowercase())
        })
        .expect("filter for the first card");
    assert!(app.current_visible_cards().len() < in_trash);

    let tree = shown(app);
    assert!(
        tree.contains(&format!("{in_trash} item(s) in Trash")),
        "{tree}"
    );
}

#[test]
fn a_trashed_card_says_when_it_went_and_can_be_deleted_for_good() {
    let mut app = default_init();
    app.navigate(Route::Trash);
    let card = app.current_visible_cards()[0].id.clone();
    let env = Env {
        system_dark: true,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    assert!(rt.a11y_json().contains("Trashed "), "{}", rt.a11y_json());

    for (key, button) in [
        (format!("card-{card}"), PointerButton::Secondary),
        ("card-menu-delete".to_owned(), PointerButton::Primary),
    ] {
        let (x, y) = rt.find(&key).unwrap_or_else(|| panic!("{key}"));
        rt.pointer_move(x, y);
        rt.button_down(x, y, button);
        rt.button_up(x, y, button);
        rt.frame(1.0 / 60.0);
        rt.frame(1.0 / 60.0);
    }
    assert!(
        rt.state.library.card_by_id(&card).is_some(),
        "asks before deleting"
    );
    rt.state.confirm_delete();
    assert!(rt.state.library.card_by_id(&card).is_none());
}
