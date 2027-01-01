//! Importing another app's export from Settings, and taking it back, against a real library.

use inkling_app::host::{DesktopArgs, boot_desktop_session, take_staged_init};
use inkling_app::state::{ModalKind, Route, SettingsTab};
use inkling_qa::QaDriver;

const EXPORT: &str = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<DL><p>
  <DT><H3>Reading</H3>
  <DL><p>
    <DT><A HREF="https://example.invalid/one" ADD_DATE="1600000000" TAGS="type,craft">On Type</A>
    <DD>Lent to me by a friend
    <DT><A HREF="https://example.invalid/two">On Paper</A>
    <DT><A HREF="https://example.invalid/three">On Ink</A>
  </DL><p>
</DL><p>"#;

#[test]
fn a_bookmarks_file_imports_with_its_details_and_undo_keeps_what_was_changed() {
    let root = tempfile::tempdir().expect("root");
    let file = root.path().join("bookmarks.html");
    std::fs::write(&file, EXPORT).expect("export file");
    let session = || {
        let args = DesktopArgs {
            library: Some(root.path().join("library")),
            demo: false,
            port: 0,
            receiver_ports: vec![0],
            links: Vec::new(),
        };
        let session = boot_desktop_session(&args).expect("boot");
        (session, QaDriver::new(take_staged_init(), (1440.0, 900.0)))
    };

    let (first, mut drv) = session();
    drv.open_modal(ModalKind::Settings(SettingsTab::Library));
    drv.click_key("settings-import-file-btn").expect("choose");
    drv.settle(2);
    drv.rt
        .resolve_file_dialog(Some(file))
        .expect("a file picker was open");
    drv.settle(2);
    // Nothing is saved until the person agrees.
    assert_eq!(drv.rt.state.modal, Some(ModalKind::ConfirmImport));
    assert_eq!(drv.rt.state.library.cards.len(), 0);
    let summary = drv
        .rt
        .state
        .pending_import
        .as_ref()
        .expect("plan")
        .summary();
    assert!(summary.starts_with("3 links from "), "{summary}");

    drv.click_key("confirm-import-btn").expect("import");
    drv.settle(2);
    assert_eq!(drv.rt.state.library.cards.len(), 3);
    first.shutdown();

    // After a restart the details are still there, searchable, and apart from the note.
    let (second, mut drv) = session();
    let library = &drv.rt.state.library;
    assert_eq!(library.cards.len(), 3);
    let one = library
        .cards
        .iter()
        .find(|c| c.title.as_deref() == Some("On Type"))
        .expect("first link")
        .clone();
    assert_eq!(one.created_at, 1_600_000_000_000);
    let imported = &library.imports[&one.id];
    assert_eq!(imported.tags, ["type", "craft"]);
    assert_eq!(imported.folder, ["Reading"]);
    assert_eq!(imported.note.as_deref(), Some("Lent to me by a friend"));
    assert_eq!(library.notes.len(), 0);
    assert_eq!(library.visible_cards(false, None, "friend").len(), 1);
    assert_eq!(library.visible_cards(false, None, "craft").len(), 1);

    // The library's own search does not know these words; they still find the link.
    drv.act(|app| {
        app.library
            .take_answer(inkling_app::state::LibraryAnswer::Query {
                query: "friend".to_owned(),
                ids: Vec::new(),
            });
    });
    assert_eq!(
        drv.rt
            .state
            .library
            .visible_cards(false, None, "friend")
            .len(),
        1
    );

    // One is renamed; Undo leaves that one.
    let id = one.id.clone();
    drv.act(move |app| {
        app.open_item(id);
        app.detail_title = rune::TextEdit::new("On Type, again");
        app.detail_dirty = true;
        app.save_active_detail();
        app.close_item();
    });
    assert_eq!(drv.rt.state.route, Route::Everything);
    drv.open_modal(ModalKind::Settings(SettingsTab::Library));
    drv.click_key("settings-undo-import-btn").expect("undo");
    drv.settle(2);
    match &drv.rt.state.modal {
        Some(ModalKind::ConfirmUndoImport(last)) => assert_eq!((last.count, last.kept), (2, 1)),
        other => panic!("expected the question first, got {other:?}"),
    }
    drv.click_key("confirm-undo-import-btn").expect("confirm");
    drv.settle(2);
    assert_eq!(drv.rt.state.library.cards.len(), 1);
    assert!(drv.rt.state.settings.last_import.is_none());
    second.shutdown();

    let (third, drv) = session();
    assert_eq!(drv.rt.state.library.cards.len(), 1);
    assert_eq!(
        drv.rt.state.library.cards[0].title.as_deref(),
        Some("On Type, again")
    );
    assert!(drv.rt.state.settings.last_import.is_none());
    third.shutdown();
}
