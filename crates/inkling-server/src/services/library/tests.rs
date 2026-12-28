use super::*;

#[tokio::test]
async fn watch_changes_emits_synthetic_resync_event_when_lagged() {
    let (tx, rx) = broadcast::channel(2);
    let mut stream = watch_changes_stream(rx);

    // Overflow the 2-slot broadcast buffer so the subscriber lags.
    for i in 0..5 {
        let _ = tx.send(LibraryChange::ItemsChanged {
            ids: vec![format!("item-{i}")],
        });
    }

    let first = stream
        .next()
        .await
        .expect("stream yielded")
        .expect("ok event");
    assert!(matches!(
        first.change,
        Some(pb::watch_changes_response::Change::SpacesChanged(true))
    ));

    // Subsequent buffered events continue to flow normally.
    let second = stream
        .next()
        .await
        .expect("second event")
        .expect("ok event");
    assert!(matches!(
        second.change,
        Some(pb::watch_changes_response::Change::ItemsChanged(_))
    ));
}

#[tokio::test]
async fn create_and_update_space_reject_blank_names_with_invalid_argument() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use inkling_core::LibraryPaths;
    use inkling_db::LibraryDb;
    use serde_json::json;
    use tempfile::tempdir;
    use tower::ServiceExt;

    let dir = tempdir().expect("tempdir");
    let paths = LibraryPaths::new(dir.path());
    paths.ensure_dirs().expect("dirs");
    let db = LibraryDb::open_in_memory().await.expect("db");
    let state = AppState::new(db, paths);
    let token = state.current_pairing_token();
    let app = crate::build_router(state);

    // Blank CreateSpace name returns 400 / invalid_argument.
    let create_blank = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/dev.getinkling.v1.LibraryService/CreateSpace")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::from(
                    serde_json::to_vec(&json!({ "name": "   \t\n  " })).expect("json"),
                ))
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(create_blank.status(), StatusCode::BAD_REQUEST);
    let body = axum::body::to_bytes(create_blank.into_body(), 1024 * 64)
        .await
        .expect("body");
    let parsed: Value = serde_json::from_slice(&body).expect("json");
    assert_eq!(parsed["code"], "invalid_argument");

    // Blank UpdateSpace name returns 400 / invalid_argument even for absent space IDs.
    let update_blank = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/dev.getinkling.v1.LibraryService/UpdateSpace")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::from(
                    serde_json::to_vec(&json!({
                        "id": "missing-space",
                        "name": "   "
                    }))
                    .expect("json"),
                ))
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(update_blank.status(), StatusCode::BAD_REQUEST);
    let body = axum::body::to_bytes(update_blank.into_body(), 1024 * 64)
        .await
        .expect("body");
    let parsed: Value = serde_json::from_slice(&body).expect("json");
    assert_eq!(parsed["code"], "invalid_argument");
}

#[tokio::test]
async fn get_item_content_and_get_article_html_return_not_found_for_missing_items() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use inkling_core::LibraryPaths;
    use inkling_db::LibraryDb;
    use serde_json::json;
    use tempfile::tempdir;
    use tower::ServiceExt;

    let dir = tempdir().expect("tempdir");
    let paths = LibraryPaths::new(dir.path());
    paths.ensure_dirs().expect("dirs");
    let db = LibraryDb::open_in_memory().await.expect("db");
    let note = db
        .create_note(CreateNoteInput {
            title: Some("Present".to_owned()),
            body: "hello".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("note");
    let state = AppState::new(db, paths);
    let token = state.current_pairing_token();
    let app = crate::build_router(state);

    for uri in [
        "/dev.getinkling.v1.LibraryService/GetItemContent",
        "/dev.getinkling.v1.LibraryService/GetArticleHtml",
    ] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::from(
                        serde_json::to_vec(&json!({ "id": "does-not-exist" })).expect("json"),
                    ))
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(resp.status(), StatusCode::NOT_FOUND, "uri={uri}");
        let body = axum::body::to_bytes(resp.into_body(), 1024 * 64)
            .await
            .expect("body");
        let parsed: Value = serde_json::from_slice(&body).expect("json");
        assert_eq!(parsed["code"], "not_found", "uri={uri}");
    }

    // Existing item without articleHtml still succeeds with 200 OK.
    let ok_html = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/dev.getinkling.v1.LibraryService/GetArticleHtml")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::from(
                    serde_json::to_vec(&json!({ "id": note.detail.id })).expect("json"),
                ))
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(ok_html.status(), StatusCode::OK);
}

#[tokio::test]
async fn single_pass_archived_card_conversion_preserves_ids_and_order() {
    use inkling_db::LibraryDb;

    let db = LibraryDb::open_in_memory().await.expect("db");
    let first = db
        .create_note(CreateNoteInput {
            title: Some("First".to_owned()),
            body: "one".to_owned(),
            metadata: None,
            sample: Some(false),
        })
        .await
        .expect("first");
    let second = db
        .create_note(CreateNoteInput {
            title: Some("Second".to_owned()),
            body: "two".to_owned(),
            metadata: None,
            sample: Some(false),
        })
        .await
        .expect("second");

    let moved = db
        .set_archived_many(&[first.detail.id.clone(), second.detail.id.clone()], true)
        .await
        .expect("archive many");
    let expected_len = moved.len();
    let (ids, cards) = collect_archived_cards_and_ids(moved);
    assert_eq!(ids.len(), expected_len);
    assert_eq!(cards.len(), expected_len);
    assert!(cards.capacity() >= expected_len);
    for (id, card) in ids.iter().zip(cards.iter()) {
        assert_eq!(id, &card.id);
    }
}

#[test]
fn sanitizes_file_names_with_bounded_preallocated_buffer() {
    assert_eq!(
        sanitize_file_name("report_2026-01.pdf"),
        "report_2026-01.pdf"
    );
    assert_eq!(sanitize_file_name("///"), "file.bin");
    assert_eq!(sanitize_file_name("."), "file.bin");
    assert_eq!(sanitize_file_name(".."), "file.bin");
    assert_eq!(sanitize_file_name(""), "file.bin");
    let long = "a".repeat(200);
    assert_eq!(sanitize_file_name(&long).len(), 120);
}

#[tokio::test]
async fn caps_batch_id_arrays_across_library_and_space_handlers() {
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use inkling_core::LibraryPaths;
    use inkling_db::LibraryDb;
    use serde_json::json;
    use tempfile::tempdir;
    use tower::ServiceExt;

    let dir = tempdir().expect("tempdir");
    let paths = LibraryPaths::new(dir.path());
    paths.ensure_dirs().expect("dirs");
    let db = LibraryDb::open_in_memory().await.expect("db");
    let state = AppState::new(db, paths);
    let token = state.current_pairing_token();
    let app = crate::build_router(state);

    let oversized: Vec<String> = (0..=MAX_BATCH_IDS).map(|i| format!("id-{i}")).collect();
    let cases = [
        (
            "/dev.getinkling.v1.LibraryService/GetCardsById",
            json!({ "ids": oversized }),
        ),
        (
            "/dev.getinkling.v1.LibraryService/SetArchivedMany",
            json!({ "ids": oversized, "archived": true }),
        ),
        (
            "/dev.getinkling.v1.LibraryService/AddItemsToSpace",
            json!({ "spaceId": "space-1", "itemIds": oversized }),
        ),
        (
            "/dev.getinkling.v1.LibraryService/RemoveItemsFromSpace",
            json!({ "spaceId": "space-1", "itemIds": oversized }),
        ),
    ];

    for (uri, payload) in cases {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::from(serde_json::to_vec(&payload).expect("json")))
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "uri={uri}");
    }

    // Exact boundary count passes validation cleanly.
    let at_limit: Vec<String> = (0..MAX_BATCH_IDS).map(|i| format!("id-{i}")).collect();
    assert!(validate_batch_ids(&at_limit, "ids").is_ok());
}

#[tokio::test]
async fn bounds_watch_changes_subscribers_and_terminates_persistently_lagging_streams() {
    use crate::state::MAX_WATCH_SUBSCRIBERS;
    use inkling_core::LibraryPaths;
    use inkling_db::LibraryDb;
    use tempfile::tempdir;

    let dir = tempdir().expect("tempdir");
    let paths = LibraryPaths::new(dir.path());
    paths.ensure_dirs().expect("dirs");
    let db = LibraryDb::open_in_memory().await.expect("db");
    let state = AppState::new(db, paths);

    // Acquire up to MAX_WATCH_SUBSCRIBERS leases; next attempt must fail closed.
    let mut active = Vec::with_capacity(MAX_WATCH_SUBSCRIBERS);
    for _ in 0..MAX_WATCH_SUBSCRIBERS {
        let sub = state
            .try_subscribe_changes()
            .expect("within subscriber limit");
        active.push(sub);
    }
    assert_eq!(state.active_watch_subscribers(), MAX_WATCH_SUBSCRIBERS);
    assert!(state.try_subscribe_changes().is_none());

    // Dropping one lease immediately releases capacity for a new subscriber.
    active.pop();
    assert_eq!(state.active_watch_subscribers(), MAX_WATCH_SUBSCRIBERS - 1);
    assert!(state.try_subscribe_changes().is_some());
    drop(active);
    assert_eq!(state.active_watch_subscribers(), 0);

    // Persistently lagging stream terminates with ResourceExhausted after threshold.
    let (tx, rx) = broadcast::channel(1);
    let mut stream = watch_changes_stream_bounded(rx, None, 1);

    // Lag #1 -> synthetic SpacesChanged resync (allowed)
    for i in 0..3 {
        let _ = tx.send(LibraryChange::ItemsChanged {
            ids: vec![format!("a-{i}")],
        });
    }
    let first = stream.next().await.expect("first").expect("resync ok");
    assert!(matches!(
        first.change,
        Some(pb::watch_changes_response::Change::SpacesChanged(true))
    ));

    // Lag #2 without draining -> exceeds max_consecutive_lags=1 and returns ResourceExhausted
    for i in 0..3 {
        let _ = tx.send(LibraryChange::ItemsChanged {
            ids: vec![format!("b-{i}")],
        });
    }
    let second = stream.next().await.expect("second");
    assert!(matches!(
        second,
        Err(err) if err.code == ErrorCode::ResourceExhausted
    ));
    assert!(stream.next().await.is_none());
}
