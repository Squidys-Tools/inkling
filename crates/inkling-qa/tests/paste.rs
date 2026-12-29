//! Pasting into the library saves what was pasted.

use inkling_app::InklingApp;
use inkling_qa::QaDriver;
use rune::{ClipboardContent, Key, Mods};

/// Presses the paste shortcut and answers it the way the system clipboard would.
fn paste(drv: &mut QaDriver, content: &str) -> bool {
    drv.press_key(
        Key::Text("v".to_owned()),
        Mods {
            cmd: true,
            ..Mods::default()
        },
    );
    let requests = drv.rt.take_paste_requests();
    let asked = !requests.is_empty();
    for request in requests {
        drv.rt
            .complete_paste(request.id, Some(ClipboardContent::new(content)));
    }
    drv.settle(4);
    asked
}

#[test]
fn the_paste_shortcut_saves_a_link_from_the_library() {
    let mut drv = QaDriver::new(InklingApp::new_empty(), (1440.0, 900.0));
    assert!(paste(&mut drv, "https://example.com/story"));
    let saved = &drv.rt.state.library.cards;
    assert_eq!(saved.len(), 1);
    assert_eq!(
        saved[0].source_url.as_deref(),
        Some("https://example.com/story")
    );
}

#[test]
fn pasting_a_saved_link_again_opens_it() {
    let mut drv = QaDriver::new(InklingApp::new_empty(), (1440.0, 900.0));
    paste(&mut drv, "https://example.com/story");
    let saved = drv.rt.state.library.cards[0].id.clone();
    drv.act(|app| app.navigate(inkling_app::Route::Everything));
    paste(&mut drv, "example.com/story/?utm_source=x");
    assert_eq!(drv.rt.state.library.cards.len(), 1);
    assert_eq!(drv.rt.state.route, inkling_app::Route::Item(saved));
}

#[test]
fn pasting_into_a_text_field_saves_nothing_of_its_own() {
    let mut drv = QaDriver::new(InklingApp::new_empty(), (1440.0, 900.0));
    drv.act(|app| {
        app.open_modal(inkling_app::ModalKind::Capture(
            inkling_app::CaptureTab::Url,
        ));
    });
    paste(&mut drv, "https://example.com/story");
    assert_eq!(drv.rt.state.library.cards.len(), 0);
}
