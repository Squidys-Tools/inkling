//! What saving from the item editor writes to the library.

use std::time::Duration;

use inkling_app::backend::{arc_sqlite_sink, snapshot_from_db};
use inkling_app::state::InklingApp;
use inkling_db::LibraryDb;
use inkling_protocol::ItemRecord;
use inkling_protocol::rpc::{CaptureUrlInput, UpdateItemInput};

/// Opens the app on a library holding one saved link that has not been read yet.
async fn app_with_saved_link() -> (LibraryDb, InklingApp, String) {
    let db = LibraryDb::open_in_memory().await.expect("db");
    let saved = db
        .capture_url(CaptureUrlInput {
            source_url: "https://example.com/essay".to_owned(),
            capture_source: None,
            title: None,
        })
        .await
        .expect("capture");
    let mut app = InklingApp::new_empty();
    app.library = snapshot_from_db(&db).await.expect("snapshot");
    app.set_persistence(arc_sqlite_sink(
        db.clone(),
        &tokio::runtime::Handle::current(),
    ));
    (db, app, saved.detail.id)
}

/// Writes are queued, so wait for the one that satisfies `done`.
async fn stored_item(db: &LibraryDb, id: &str, done: impl Fn(&ItemRecord) -> bool) -> ItemRecord {
    for _ in 0..200 {
        let item = db.get_item(id).await.expect("get").expect("item");
        if done(&item) {
            return item;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the edit never reached the library");
}

fn page_read(id: &str, title: Option<&str>, body: Option<&str>) -> UpdateItemInput {
    UpdateItemInput {
        id: id.to_owned(),
        title: title.map(str::to_owned),
        description: None,
        body: body.map(str::to_owned),
        body_format: None,
        note: None,
        source_url: None,
        source_label: None,
        local_asset_path: None,
        thumbnail_path: None,
        metadata: None,
        metadata_patch: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn saving_a_note_keeps_what_was_read_from_the_page_meanwhile() {
    let (db, mut app, id) = Box::pin(app_with_saved_link()).await;
    app.open_item(id.clone());
    // The background reader finishes after the app loaded the item.
    db.update_item(page_read(&id, Some("The essay"), Some("Its full text.")))
        .await
        .expect("page read");

    app.detail_note = rune::TextEdit::new("worth rereading");
    app.save_active_detail();

    let item = stored_item(&db, &id, |item| !item.detail.note.is_empty()).await;
    assert_eq!(item.detail.note, "worth rereading");
    assert_eq!(item.detail.title.as_deref(), Some("The essay"));
    assert_eq!(item.detail.body, "Its full text.");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cleared_title_stays_cleared() {
    let (db, mut app, id) = Box::pin(app_with_saved_link()).await;
    db.update_item(page_read(&id, Some("The essay"), None))
        .await
        .expect("title");
    app.library = snapshot_from_db(&db).await.expect("snapshot");
    app.open_item(id.clone());

    app.detail_title = rune::TextEdit::new("");
    app.save_active_detail();

    stored_item(&db, &id, |item| item.detail.title.is_none()).await;
    assert_eq!(app.library.cards[0].title, None);
}
