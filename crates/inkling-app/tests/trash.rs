//! The Trash header.

use inkling_app::state::{InklingApp, KindFilter, Route};
use inkling_app::{default_init, root_view};
use rune::{Env, Runtime};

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
