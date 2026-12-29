//! A saved video opens on its player.

use std::time::Duration;

use inkling_app::root_view;
use inkling_app::state::InklingApp;
use inkling_app_state::demo_library_store;
use rune::{Env, Runtime};

#[test]
fn a_video_that_cannot_play_says_so_and_keeps_its_text() {
    let library = std::env::temp_dir().join(format!("inkling-video-{}", std::process::id()));
    std::fs::create_dir_all(&library).expect("tempdir");
    std::fs::write(library.join("clip.mp4"), b"not a video").expect("file");

    let mut app = InklingApp::new_empty();
    app.library = demo_library_store();
    app.pictures.set_library(library.clone());
    let card = &mut app.library.cards[0];
    "video".clone_into(&mut card.kind);
    card.local_asset_path = Some("clip.mp4".to_owned());
    let id = card.id.clone();
    app.open_item(id);

    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    let mut at = 0.0;
    for _ in 0..500 {
        rt.invalidate();
        at += 1.0 / 60.0;
        rt.frame(at);
        if rt.find("detail-video-failed").is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(rt.find("detail-video-failed").is_some());

    let (x, y) = rt.find("detail-reader-toggle").expect("the Edit button");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for _ in 0..2 {
        at += 1.0 / 60.0;
        rt.frame(at);
    }
    assert!(rt.find("detail-body-editor").is_some());
    assert!(rt.state.video.player("clip.mp4").is_none());
    let _ = std::fs::remove_dir_all(&library);
}
