//! What a card says after the app is closed and opened again.

use std::pin::Pin;
use std::time::Duration;

use inkling_app::backend::{arc_sqlite_sink, snapshot_from_db};
use inkling_app::state::{CaptureTab, InklingApp};
use inkling_db::LibraryDb;
use inkling_protocol::LibraryCard;
use inkling_protocol::rpc::{CreateNoteInput, CreateQuoteInput};
use rune::TextEdit;

// The app's state is large, so the future that builds it is kept on the heap.
fn app_on(db: &LibraryDb) -> Pin<Box<dyn Future<Output = InklingApp> + '_>> {
    Box::pin(async move {
        let mut app = InklingApp::new_empty();
        app.library = snapshot_from_db(db).await.expect("snapshot");
        app.set_persistence(arc_sqlite_sink(
            db.clone(),
            &tokio::runtime::Handle::current(),
        ));
        app
    })
}

/// Writes are queued, so wait until the library holds `count` cards that satisfy `done`.
async fn reopened(
    db: &LibraryDb,
    count: usize,
    done: impl Fn(&LibraryCard) -> bool,
) -> Vec<LibraryCard> {
    for _ in 0..200 {
        let cards = snapshot_from_db(db).await.expect("snapshot").cards;
        if cards.iter().filter(|card| done(card)).count() == count {
            return cards;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the library never held what was saved");
}

fn words(cards: &[LibraryCard], kind: &str) -> (Option<String>, Option<String>) {
    let card = cards
        .iter()
        .find(|card| card.kind.eq_ignore_ascii_case(kind))
        .unwrap_or_else(|| panic!("no {kind} card"));
    (card.title.clone(), card.description.clone())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_quote_a_note_and_a_link_read_the_same_after_reopening() {
    let db = LibraryDb::open_in_memory().await.expect("db");
    let mut app = Box::pin(app_on(&db)).await;
    app.capture.quote_text = TextEdit::new("Stay curious.");
    app.capture.quote_attribution = TextEdit::new("A. Reader");
    app.submit_capture(CaptureTab::Quote);
    app.capture.note_body = TextEdit::new("Groceries\n\nmilk and eggs");
    app.submit_capture(CaptureTab::Note);
    app.capture.url_input = TextEdit::new("https://example.com/essay");
    app.submit_capture(CaptureTab::Url);

    let cards = reopened(&db, 3, |_| true).await;
    for kind in ["quote", "note"] {
        assert_eq!(
            words(&cards, kind),
            words(&app.library.cards, kind),
            "{kind}"
        );
    }
    // The link's card shows its site, and the page's title can still take its place.
    assert_eq!(words(&cards, "article").0.as_deref(), Some("example.com"));
    let link = cards
        .iter()
        .find(|card| card.kind.eq_ignore_ascii_case("article"))
        .expect("link");
    let stored = db.get_item(&link.id).await.expect("get").expect("item");
    assert_eq!(stored.detail.title, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_quote_and_a_note_saved_from_outside_the_app_show_their_words() {
    let db = LibraryDb::open_in_memory().await.expect("db");
    db.create_quote(CreateQuoteInput {
        body: "Stay curious.".to_owned(),
        attribution: None,
        source_url: Some("https://example.com/essay".to_owned()),
        metadata: None,
        sample: None,
    })
    .await
    .expect("quote");
    db.create_note(CreateNoteInput {
        title: None,
        body: "milk and eggs".to_owned(),
        metadata: None,
        sample: None,
    })
    .await
    .expect("note");

    let cards = snapshot_from_db(&db).await.expect("snapshot").cards;
    assert_eq!(
        words(&cards, "quote"),
        (Some("Stay curious.".to_owned()), None)
    );
    assert_eq!(
        words(&cards, "note"),
        (None, Some("milk and eggs".to_owned()))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edited_quote_keeps_its_new_words() {
    let db = LibraryDb::open_in_memory().await.expect("db");
    let mut app = Box::pin(app_on(&db)).await;
    app.capture.quote_text = TextEdit::new("Stay curius.");
    app.submit_capture(CaptureTab::Quote);
    let id = app.library.cards[0].id.clone();
    app.open_item(id);
    app.detail_body = TextEdit::new("Stay curious.");
    app.save_active_detail();

    assert_eq!(app.library.cards[0].title.as_deref(), Some("Stay curious."));
    reopened(&db, 1, |card| {
        card.title.as_deref() == Some("Stay curious.")
    })
    .await;
}
