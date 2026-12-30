//! Opening a saved post or link shows what was saved, not an empty notes box.

use inkling_app::state::InklingApp;
use inkling_app::{default_init, root_view};
use inkling_protocol::ItemKind;
use rune::{Env, Runtime};

fn window(app: InklingApp) -> Runtime<InklingApp> {
    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    rt
}

fn press(rt: &mut Runtime<InklingApp>, key: &str) {
    let (x, y) = rt.find(key).expect(key);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0);
    rt.frame(1.0 + 1.0 / 60.0);
}

#[test]
fn a_saved_item_opens_as_itself_and_can_still_be_edited() {
    for kind in [
        ItemKind::Post,
        ItemKind::Article,
        ItemKind::Video,
        ItemKind::Pdf,
        ItemKind::File,
        ItemKind::Book,
    ] {
        let mut app = default_init();
        let card = app
            .library
            .cards
            .iter_mut()
            .find(|card| ItemKind::parse_or_default(&card.kind) == kind)
            .unwrap_or_else(|| panic!("a {kind:?}"));
        // Nothing but the saved item: no page text kept and no file to play or page through.
        card.has_article_content = false;
        card.local_asset_path = None;
        let id = card.id.clone();
        app.library.articles.remove(&id);
        app.open_item(id);
        let mut rt = window(app);

        assert!(rt.find("detail-saved-page").is_some(), "{kind:?}");
        assert!(rt.find("detail-body-editor").is_none(), "{kind:?}");

        press(&mut rt, "detail-reader-toggle");
        assert!(rt.find("detail-body-editor").is_some(), "{kind:?}");
        press(&mut rt, "detail-reader-toggle");
        assert!(rt.find("detail-saved-page").is_some(), "{kind:?}");
    }
}
