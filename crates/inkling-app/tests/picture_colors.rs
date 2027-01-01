//! The colors measured from a picture show beside it.

use inkling_app::root_view;
use inkling_app::state::InklingApp;
use inkling_app_state::demo_library_store;
use rune::{Env, Runtime};

#[test]
fn a_pictures_colors_show_beside_it() {
    let mut app = InklingApp::new_empty();
    app.library = demo_library_store();
    let card = app
        .library
        .cards
        .iter_mut()
        .find(|card| card.local_asset_path.as_deref() == Some("samples/great-wave.webp"))
        .expect("the picture");
    card.palette = Some(vec!["#1030d0".to_owned(), "#f0f0f0".to_owned()]);
    let id = card.id.clone();
    app.open_item(id);

    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);

    assert!(rt.find("inspector-palette").is_some());
}
