//! The open item's ways out: its web page, its link and its file.

use inkling_app::root_view;
use inkling_app::state::{InklingApp, Route};
use inkling_app_state::demo_library_store;
use rune::{Env, Runtime};

#[test]
fn an_open_item_can_be_followed_to_its_page_and_file() {
    let mut app = InklingApp::new_empty();
    app.library = demo_library_store();
    let card = app.library.cards.first_mut().expect("a demo card");
    card.source_url = Some("https://example.com/page".to_owned());
    card.local_asset_path = Some("assets/items/one/file.pdf".to_owned());
    let id = card.id.clone();
    app.pictures.set_library("/library".into());
    app.route = Route::Item(id);

    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);

    let mut press = |key: &str| {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
    };
    press("detail-open-link-btn");
    press("detail-copy-link-btn");
    press("detail-show-file-btn");

    assert_eq!(rt.take_url_requests(), ["https://example.com/page"]);
    let shown = rt.take_path_requests();
    assert_eq!(shown.len(), 1, "{shown:?}");
}
