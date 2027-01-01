//! A post's card shows its pictures, the post it quotes and its poll.

use inkling_app::root_view;
use inkling_app::state::InklingApp;
use inkling_app_state::demo_library_store;
use rune::{Env, Runtime};
use serde_json::json;

#[test]
fn a_post_card_shows_its_quote_and_poll() {
    let mut app = InklingApp::new_empty();
    app.library = demo_library_store();
    let mut card = app.library.visible_cards(false, None, "")[0].clone();
    "post".clone_into(&mut card.kind);
    card.title = Some("Mara Okafor's post".to_owned());
    card.thumbnail_path = None;
    card.local_asset_path = None;
    card.metadata.social = Some(json!({
        "authorName": "Mara Okafor",
        "text": "Which tide?",
        "quote": { "authorName": "Tomas Rey", "text": "Herons at the weir" },
        "poll": [ { "label": "Spring", "votes": 3 }, { "label": "Neap", "votes": 1 } ],
    }));
    app.library.cards = vec![card];

    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);

    let shown = rt.a11y_json();
    for words in [
        "Which tide?",
        "Tomas Rey",
        "Herons at the weir",
        "Spring",
        "75%",
        "25%",
    ] {
        assert!(shown.contains(words), "{words}\n{shown}");
    }
}

#[test]
fn a_post_card_shows_only_the_pictures_in_its_own_folder() {
    let mut app = InklingApp::new_empty();
    app.library = demo_library_store();
    let mut card = app.library.visible_cards(false, None, "")[0].clone();
    "post".clone_into(&mut card.kind);
    card.thumbnail_path = None;
    card.local_asset_path = None;
    let folder = format!("assets/items/{}", card.id);
    let own = |name: &str| format!("{folder}/{name}");
    card.metadata.social = Some(json!({
        "text": "Which tide?",
        "media": [
            { "kind": "photo", "path": own("x-media-0.png") },
            { "kind": "gif", "path": own("x-media-1.png") },
            { "kind": "photo", "path": own("../other/thumb.png") },
            { "kind": "photo", "path": "/etc/hostname" },
        ],
        "quote": {
            "text": "Herons at the weir",
            "media": [ { "kind": "video", "path": own("x-quote-media-0.png") } ],
        },
        "avatarPath": own("x-avatar.png"),
        "replyTo": { "handle": "tomas_rey" },
        "linkCard": {
            "domain": "example.org",
            "title": "Tide tables",
            "large": false,
            "imagePath": own("x-card.png"),
        },
        // How an imported library keeps a poll.
        "poll": { "choices": [ { "label": "Spring", "votes": 2 } ], "final": true },
    }));
    app.library.cards = vec![card];

    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);

    let shown = rt.a11y_json();
    for words in [
        "GIF",
        "▶ Video",
        "Spring",
        "100%",
        "Replying to @tomas_rey",
        "example.org",
        "Tide tables",
    ] {
        assert!(shown.contains(words), "{words}\n{shown}");
    }
    let drawn = |path: String| rt.find(&format!("picture-{path}")).is_some();
    for name in [
        "x-media-0.png",
        "x-media-1.png",
        "x-quote-media-0.png",
        "x-avatar.png",
        "x-card.png",
    ] {
        assert!(drawn(own(name)), "{name}\n{shown}");
    }
    assert!(!drawn(own("../other/thumb.png")));
    assert!(!drawn("/etc/hostname".to_owned()));
}
