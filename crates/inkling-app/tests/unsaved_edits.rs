//! A note is written as soon as its typing pauses.

use std::time::{Duration, Instant};

use inkling_app::default_init;

#[test]
fn a_note_is_written_once_typing_pauses_and_keeps_a_sample() {
    let mut app = default_init();
    let id = app.library.cards[0].id.clone();
    app.library.cards[0].metadata.sample = Some(true);
    app.open_item(id.clone());
    app.detail_note = rune::TextEdit::new("half a thou");
    app.detail_dirty = true;

    let start = Instant::now();
    assert!(app.save_note_if_settled(start).is_some());
    app.detail_note = rune::TextEdit::new("half a thought");
    assert!(
        app.save_note_if_settled(start + Duration::from_secs(5))
            .is_some(),
        "still typing"
    );
    assert!(!app.library.notes.contains_key(&id));

    assert!(
        app.save_note_if_settled(start + Duration::from_secs(10))
            .is_none()
    );
    assert_eq!(app.library.notes[&id], "half a thought");
    assert!(!app.detail_dirty);
    assert_eq!(app.library.cards[0].metadata.sample, None);
}
