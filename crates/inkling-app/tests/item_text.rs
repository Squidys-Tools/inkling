//! The panel beside an item shows what was read from its picture or PDF.

use inkling_app::root_view;
use inkling_app::state::InklingApp;
use inkling_app_state::demo_library_store;
use rune::{Env, Runtime};

#[test]
fn text_read_from_a_pdf_shows_beside_it() {
    let mut app = InklingApp::new_empty();
    app.library = demo_library_store();
    let id = app.library.visible_cards(false, None, "")[0].id.clone();
    let card = app
        .library
        .cards
        .iter_mut()
        .find(|card| card.id == id)
        .expect("the card");
    "pdf".clone_into(&mut card.kind);
    "Minutes of the allotment society".clone_into(&mut card.ocr_text);
    app.library.bodies.remove(&id);
    app.open_item(id);

    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);

    assert!(rt.find("inspector-item-text").is_some());
}
