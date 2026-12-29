//! The reader draws a saved article with its shape.

use inkling_app::root_view;
use inkling_app::state::InklingApp;
use inkling_app_state::demo_library_store;
use rune::{Env, Runtime};

#[test]
fn the_reader_draws_headings_and_links_rather_than_their_marks() {
    let mut app = InklingApp::new_empty();
    app.library = demo_library_store();
    let id = app
        .library
        .articles
        .keys()
        .next()
        .expect("an article")
        .clone();
    app.open_item(id.clone());
    app.library.formatted = Some((
        id,
        "## Reading the tide\n\nSee [the tables](<https://example.org/tables>).".to_owned(),
    ));

    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);

    let shown = rt.a11y_json();
    for words in ["Reading the tide", "the tables"] {
        assert!(shown.contains(words), "{words}\n{shown}");
    }
    for marks in ["## ", "](<"] {
        assert!(!shown.contains(marks), "{marks}\n{shown}");
    }
}
