//! A picture opened on its own can be zoomed into.

use std::sync::Arc;
use std::time::Duration;

use inkling_app::root_view;
use inkling_app::state::InklingApp;
use inkling_app_state::demo_library_store;
use rune::{Env, Runtime};

#[test]
fn a_click_zooms_into_a_picture_and_another_fits_it() {
    let mut app = InklingApp::new_empty();
    app.library = demo_library_store();
    app.pictures.start(Arc::new(|| {}));
    let id = app
        .library
        .cards
        .iter()
        .find(|card| card.local_asset_path.as_deref() == Some("samples/great-wave.webp"))
        .expect("the picture")
        .id
        .clone();
    app.open_item(id);

    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    // Short enough that the picture's own pixels do not fit.
    let mut rt = Runtime::new(app, root_view, (1100.0, 500.0), env);
    let mut at = 0.0;
    let mut frame = |rt: &mut Runtime<InklingApp>| {
        at += 1.0 / 60.0;
        rt.frame(at);
    };
    // The picture is decoded on another thread.
    for _ in 0..500 {
        // The window redraws when a picture arrives; here it is asked to.
        rt.invalidate();
        frame(&mut rt);
        if rt.find("detail-picture").is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    frame(&mut rt);
    let fitted = rt.state.zoom.level();
    assert!(fitted < 100, "fitted at {fitted}%");

    for level in [100, fitted] {
        let (x, y) = rt.find("detail-picture").expect("the picture");
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        frame(&mut rt);
        assert_eq!(rt.state.zoom.level(), level);
    }
}
