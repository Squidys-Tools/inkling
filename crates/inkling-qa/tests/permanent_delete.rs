//! Nothing is deleted for good until the person says so.

use inkling_app::host::{DesktopArgs, boot_desktop_session, take_staged_init};
use inkling_app::{InklingApp, Route};
use inkling_qa::QaDriver;

#[test]
fn emptying_the_trash_asks_first() {
    let root = tempfile::tempdir().expect("root");
    let args = DesktopArgs {
        library: Some(root.path().join("library")),
        demo: false,
        port: 0,
        receiver_ports: vec![0],
        links: Vec::new(),
    };
    let session = boot_desktop_session(&args).expect("boot");
    let mut drv = QaDriver::new(take_staged_init(), (1440.0, 900.0));
    drv.act(InklingApp::create_untitled_note_and_open);
    let id = drv.rt.state.library.cards[0].id.clone();
    drv.act(|app| {
        app.set_item_archived(&id, true);
        app.navigate(Route::Trash);
    });

    drv.click_key("trash-empty-btn").expect("empty");
    drv.settle(2);
    assert_eq!(drv.rt.state.library.cards.len(), 1);
    drv.click_key("confirm-delete-cancel-btn").expect("cancel");
    drv.settle(2);
    assert_eq!(drv.rt.state.library.cards.len(), 1);
    assert!(drv.rt.state.modal.is_none());

    drv.click_key("trash-empty-btn").expect("empty");
    drv.settle(2);
    drv.click_key("confirm-delete-btn").expect("confirm");
    drv.settle(2);
    assert_eq!(drv.rt.state.library.cards.len(), 0);
    session.shutdown();
}
