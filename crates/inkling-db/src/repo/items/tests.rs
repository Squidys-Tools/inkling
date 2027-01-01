use crate::entities::space_item;
use crate::repo::{MAX_TITLE_BYTES, MAX_URL_BYTES};
use crate::{DbError, LibraryDb};
use inkling_core::LibraryPaths;
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput, UpdateItemInput};
use inkling_protocol::{CardScope, ItemKind, KindCount};
use sea_orm::{ConnectionTrait, DbBackend, EntityTrait, Statement};
use serde_json::{Map, Value};

#[tokio::test]
async fn crud_pagination_archive_and_samples_work_end_to_end() {
    let db = LibraryDb::open_in_memory().await.expect("open");

    let n1 = db
        .create_note(CreateNoteInput {
            title: Some("First Note".to_owned()),
            body: "hello".to_owned(),
            metadata: None,
            sample: Some(true),
        })
        .await
        .expect("create n1");
    assert!(!n1.existing);

    let q1 = db
        .create_quote(CreateQuoteInput {
            body: "Stay hungry".to_owned(),
            attribution: Some("Example".to_owned()),
            source_url: None,
            metadata: None,
            sample: None,
        })
        .await
        .expect("create q1");

    let u1 = db
        .capture_url(CaptureUrlInput {
            source_url: "https://www.rust-lang.org".to_owned(),
            capture_source: Some("extension".to_owned()),
            title: Some("Rust".to_owned()),
        })
        .await
        .expect("capture u1");
    assert!(!u1.existing);
    assert_eq!(u1.detail.source_label.as_deref(), Some("rust-lang.org"));

    // Duplicate URL capture returns existing item cleanly.
    let u1_dup = db
        .capture_url(CaptureUrlInput {
            source_url: "https://www.rust-lang.org".to_owned(),
            capture_source: None,
            title: None,
        })
        .await
        .expect("dup");
    assert!(u1_dup.existing);
    assert_eq!(u1_dup.detail.id, u1.detail.id);

    // Keyset pagination across 3 items with page size 2.
    let page1 = db
        .list_cards(&CardScope::Active {}, None, 2)
        .await
        .expect("page1");
    assert_eq!(page1.total, 3);
    assert_eq!(page1.cards.len(), 2);
    assert!(page1.next.is_some());

    let page2 = db
        .list_cards(&CardScope::Active {}, page1.next.as_deref(), 2)
        .await
        .expect("page2");
    assert_eq!(page2.cards.len(), 1);
    assert!(page2.next.is_none());

    // Archive & restore batching only reports moved cards.
    let moved = db
        .set_archived_many(&[q1.detail.id.clone(), "missing".to_owned()], true)
        .await
        .expect("archive many");
    assert_eq!(moved.len(), 1);
    assert!(moved[0].archived);

    let deleted_archived = db.delete_archived().await.expect("delete archived");
    assert_eq!(deleted_archived, vec![q1.detail.id]);

    // Sample count and removal.
    assert_eq!(db.sample_count().await.expect("sample count"), 1);
    let removed = db.remove_samples().await.expect("remove samples");
    assert_eq!(removed, vec![n1.detail.id]);
    assert_eq!(db.sample_count().await.expect("sample count after"), 0);
}

#[tokio::test]
async fn list_cards_ignores_malformed_or_negative_cursors_and_clamps_limit() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    for i in 0..3 {
        db.create_note(CreateNoteInput {
            title: Some(format!("Note {i}")),
            body: "body".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("create");
    }

    for bad_cursor in ["", "not-a-cursor", "abc:id_1", ":id_1", "123:", "-42:id_1"] {
        let page = db
            .list_cards(&CardScope::Active {}, Some(bad_cursor), 10)
            .await
            .expect("graceful fallback");
        assert_eq!(page.cards.len(), 3, "cursor={bad_cursor}");
        assert_eq!(page.total, 3);
    }

    // Zero limit clamps to 1; huge limit clamps safely to MAX_PAGE_LIMIT.
    let zero_page = db
        .list_cards(&CardScope::Active {}, None, 0)
        .await
        .expect("zero limit");
    assert_eq!(zero_page.cards.len(), 1);
    assert!(zero_page.next.is_some());

    let large_page = db
        .list_cards(&CardScope::Active {}, None, 10_000)
        .await
        .expect("large limit");
    assert_eq!(large_page.cards.len(), 3);
}

#[tokio::test]
async fn update_item_trims_blank_titles_merges_metadata_and_recovers_corrupt_json() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    let mut initial_meta = Map::new();
    initial_meta.insert("keep".to_owned(), Value::String("original".to_owned()));
    initial_meta.insert("removeMe".to_owned(), Value::Bool(true));

    let created = db
        .create_note(CreateNoteInput {
            title: Some("Initial".to_owned()),
            body: "body".to_owned(),
            metadata: Some(initial_meta),
            sample: None,
        })
        .await
        .expect("create");

    // Padded title is trimmed; metadata_patch preserves untouched keys and deletes nulls.
    let mut patch = Map::new();
    patch.insert("added".to_owned(), Value::from(42));
    patch.insert("removeMe".to_owned(), Value::Null);
    let updated = db
        .update_item(UpdateItemInput {
            id: created.detail.id.clone(),
            title: Some("   Trimmed Title   ".to_owned()),
            description: None,
            body: None,
            body_format: None,
            note: None,
            source_url: None,
            source_label: None,
            local_asset_path: None,
            thumbnail_path: None,
            metadata: None,
            metadata_patch: Some(patch),
        })
        .await
        .expect("update 1");
    assert_eq!(updated.title.as_deref(), Some("Trimmed Title"));

    let fetched = db
        .get_item(&created.detail.id)
        .await
        .expect("get")
        .expect("some");
    assert_eq!(
        fetched.detail.metadata.get("keep"),
        Some(&Value::String("original".to_owned()))
    );
    assert_eq!(fetched.detail.metadata.get("added"), Some(&Value::from(42)));
    assert!(!fetched.detail.metadata.contains_key("removeMe"));

    // Blank whitespace-only title clears title to None.
    let cleared = db
        .update_item(UpdateItemInput {
            id: created.detail.id.clone(),
            title: Some("   \t\n  ".to_owned()),
            description: None,
            body: None,
            body_format: None,
            note: None,
            source_url: None,
            source_label: None,
            local_asset_path: None,
            thumbnail_path: None,
            metadata: None,
            metadata_patch: None,
        })
        .await
        .expect("clear title");
    assert_eq!(cleared.title, None);

    // Corrupt stored metadata JSON is recovered safely during metadata_patch.
    db.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE items SET metadata = ?1 WHERE id = ?2",
            ["{corrupt-json".into(), created.detail.id.clone().into()],
        ))
        .await
        .expect("corrupt");

    let mut recovery_patch = Map::new();
    recovery_patch.insert("recovered".to_owned(), Value::Bool(true));
    db.update_item(UpdateItemInput {
        id: created.detail.id.clone(),
        title: None,
        description: None,
        body: None,
        body_format: None,
        note: None,
        source_url: None,
        source_label: None,
        local_asset_path: None,
        thumbnail_path: None,
        metadata: None,
        metadata_patch: Some(recovery_patch),
    })
    .await
    .expect("recover metadata");

    let after = db
        .get_item(&created.detail.id)
        .await
        .expect("get after")
        .expect("some");
    assert_eq!(
        after.detail.metadata.get("recovered"),
        Some(&Value::Bool(true))
    );
}

#[tokio::test]
async fn recapture_existing_url_preserves_original_created_at_timestamp() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    let first = db
        .capture_url(CaptureUrlInput {
            source_url: "https://example.com/durable".to_owned(),
            capture_source: Some("cli".to_owned()),
            title: None,
        })
        .await
        .expect("first capture");
    assert!(!first.existing);

    let original_created_at = 1_600_000_000_000_i64;
    db.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE items SET created_at = ?1, updated_at = ?1 WHERE id = ?2",
            [original_created_at.into(), first.detail.id.clone().into()],
        ))
        .await
        .expect("backdate");

    // Re-capturing while active backfills missing title without altering created_at.
    let second = db
        .capture_url(CaptureUrlInput {
            source_url: "https://example.com/durable".to_owned(),
            capture_source: Some("extension".to_owned()),
            title: Some("Durable Article".to_owned()),
        })
        .await
        .expect("second capture");
    assert!(second.existing);
    assert_eq!(second.detail.id, first.detail.id);
    assert_eq!(second.detail.created_at, original_created_at);
    assert_eq!(second.detail.title.as_deref(), Some("Durable Article"));

    // Archiving and re-capturing restores the original item while preserving created_at.
    db.set_archived(&first.detail.id, true)
        .await
        .expect("archive");
    let restored = db
        .capture_url(CaptureUrlInput {
            source_url: "https://example.com/durable".to_owned(),
            capture_source: None,
            title: Some("Ignored Replacement".to_owned()),
        })
        .await
        .expect("restore capture");
    assert!(restored.existing);
    assert_eq!(restored.detail.id, first.detail.id);
    assert!(!restored.detail.archived);
    assert_eq!(restored.detail.created_at, original_created_at);
    assert_eq!(restored.detail.title.as_deref(), Some("Durable Article"));
}

#[tokio::test]
async fn get_kind_counts_excludes_archived_items_and_updates_on_restore() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    let n1 = db
        .create_note(CreateNoteInput {
            title: Some("N1".to_owned()),
            body: "one".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("n1");
    let n2 = db
        .create_note(CreateNoteInput {
            title: Some("N2".to_owned()),
            body: "two".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("n2");
    let q1 = db
        .create_quote(CreateQuoteInput {
            body: "Quote".to_owned(),
            attribution: None,
            source_url: None,
            metadata: None,
            sample: None,
        })
        .await
        .expect("q1");

    let initial = db.get_kind_counts().await.expect("initial counts");
    assert_eq!(
        initial,
        vec![
            KindCount {
                kind: ItemKind::Note,
                count: 2
            },
            KindCount {
                kind: ItemKind::Quote,
                count: 1
            },
        ]
    );

    // Archive one note and the only quote; archived items must be excluded.
    db.set_archived(&n1.detail.id, true).await.expect("arch n1");
    db.set_archived(&q1.detail.id, true).await.expect("arch q1");
    let after_archive = db.get_kind_counts().await.expect("after archive");
    assert_eq!(
        after_archive,
        vec![KindCount {
            kind: ItemKind::Note,
            count: 1
        }]
    );

    // Archiving the last note yields an empty list; restoring brings it back.
    db.set_archived(&n2.detail.id, true).await.expect("arch n2");
    assert_eq!(db.get_kind_counts().await.expect("empty").len(), 0);

    db.set_archived(&n1.detail.id, false)
        .await
        .expect("restore n1");
    let after_restore = db.get_kind_counts().await.expect("after restore");
    assert_eq!(
        after_restore,
        vec![KindCount {
            kind: ItemKind::Note,
            count: 1
        }]
    );
}

#[tokio::test]
async fn cards_by_id_preserves_order_handles_duplicates_and_skips_missing() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    let a = db
        .create_note(CreateNoteInput {
            title: Some("Alpha".to_owned()),
            body: "a".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("a");
    let b = db
        .create_note(CreateNoteInput {
            title: Some("Beta".to_owned()),
            body: "b".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("b");

    let distinct = db
        .cards_by_id(&[
            b.detail.id.clone(),
            "missing".to_owned(),
            a.detail.id.clone(),
        ])
        .await
        .expect("distinct");
    let distinct_ids: Vec<&str> = distinct.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        distinct_ids,
        vec![b.detail.id.as_str(), a.detail.id.as_str()]
    );

    let duped = db
        .cards_by_id(&[
            a.detail.id.clone(),
            "missing".to_owned(),
            a.detail.id.clone(),
            b.detail.id.clone(),
        ])
        .await
        .expect("duped");
    let duped_ids: Vec<&str> = duped.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        duped_ids,
        vec![
            a.detail.id.as_str(),
            a.detail.id.as_str(),
            b.detail.id.as_str()
        ]
    );
    assert_eq!(db.cards_by_id(&[]).await.expect("empty").len(), 0);
}

#[tokio::test]
async fn sample_queries_handle_corrupt_json_and_only_match_boolean_true() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    let sample_note = db
        .create_note(CreateNoteInput {
            title: Some("Sample".to_owned()),
            body: "s".to_owned(),
            metadata: None,
            sample: Some(true),
        })
        .await
        .expect("sample");
    let mut int_meta = Map::new();
    int_meta.insert("sample".to_owned(), Value::from(1));
    let int_note = db
        .create_note(CreateNoteInput {
            title: Some("IntFlag".to_owned()),
            body: "i".to_owned(),
            metadata: Some(int_meta),
            sample: None,
        })
        .await
        .expect("int");
    let corrupt_note = db
        .create_note(CreateNoteInput {
            title: Some("Corrupt".to_owned()),
            body: "c".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("corrupt");
    db.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "UPDATE items SET metadata = ?1 WHERE id = ?2",
            ["{broken-json".into(), corrupt_note.detail.id.clone().into()],
        ))
        .await
        .expect("corrupt meta");

    assert_eq!(db.sample_count().await.expect("count"), 1);
    let removed = db.remove_samples().await.expect("remove");
    assert_eq!(removed, vec![sample_note.detail.id]);
    assert_eq!(db.sample_count().await.expect("count after"), 0);
    assert!(
        db.get_item(&int_note.detail.id)
            .await
            .expect("int")
            .is_some()
    );
    assert!(
        db.get_item(&corrupt_note.detail.id)
            .await
            .expect("corrupt")
            .is_some()
    );
}

#[tokio::test]
async fn kind_counts_aggregates_case_variants_ignores_unknown_and_breaks_ties() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    let n1 = db
        .create_note(CreateNoteInput {
            title: Some("N1".to_owned()),
            body: "a".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("n1");
    let _q1 = db
        .create_quote(CreateQuoteInput {
            body: "q1".to_owned(),
            attribution: None,
            source_url: None,
            metadata: None,
            sample: None,
        })
        .await
        .expect("q1");
    // Insert a lowercase kind variant and an unknown kind directly.
    db.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO items (id, kind, body, body_format, note, ocr_text, metadata, created_at, updated_at, archived, favorite)                  VALUES ('lower-note', 'note', '', 'md', '', '', '{}', 1, 1, 0, 0),                         ('unknown-row', 'Mystery', '', 'md', '', '', '{}', 1, 1, 0, 0)",
            [],
        ))
        .await
        .expect("insert raw");
    let _ = n1;

    let counts = db.kind_counts().await.expect("kind_counts");
    assert_eq!(
        counts,
        vec![
            KindCount {
                kind: ItemKind::Note,
                count: 2
            },
            KindCount {
                kind: ItemKind::Quote,
                count: 1
            },
        ]
    );
}

#[tokio::test]
async fn narrow_content_and_article_html_queries_handle_valid_empty_and_corrupt_rows() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    let mut meta = Map::new();
    meta.insert(
        "articleHtml".to_owned(),
        Value::String("<article>Hello</article>".to_owned()),
    );
    let with_html = db
        .create_note(CreateNoteInput {
            title: Some("Article".to_owned()),
            body: "Markdown body".to_owned(),
            metadata: Some(meta),
            sample: None,
        })
        .await
        .expect("with_html");

    let content = db
        .get_item_content(&with_html.detail.id)
        .await
        .expect("content");
    assert_eq!(content.id, with_html.detail.id);
    assert_eq!(content.body, "Markdown body");
    assert_eq!(content.body_format, "md");
    assert!(matches!(
        db.get_item_content("missing").await,
        Err(DbError::NotFound(_))
    ));

    assert_eq!(
        db.get_article_html(&with_html.detail.id)
            .await
            .expect("html")
            .as_deref(),
        Some("<article>Hello</article>")
    );
    assert_eq!(db.get_article_html("missing").await.expect("missing"), None);

    // Empty string, non-string, and corrupt JSON all yield None safely.
    for bad_meta in [
        r#"{"articleHtml":""}"#,
        r#"{"articleHtml":123}"#,
        "{corrupt",
    ] {
        db.conn()
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "UPDATE items SET metadata = ?1 WHERE id = ?2",
                [bad_meta.into(), with_html.detail.id.clone().into()],
            ))
            .await
            .expect("update meta");
        assert_eq!(
            db.get_article_html(&with_html.detail.id)
                .await
                .expect("bad meta"),
            None
        );
    }
}

#[tokio::test]
async fn rejects_oversized_metadata_json_and_field_lengths_before_persisting() {
    use crate::repo::mapping::MAX_METADATA_JSON_BYTES;

    let db = LibraryDb::open_in_memory().await.expect("open");

    let mut huge_meta = Map::new();
    huge_meta.insert(
        "blob".to_owned(),
        Value::String("x".repeat(MAX_METADATA_JSON_BYTES + 1)),
    );
    let meta_err = db
        .create_note(CreateNoteInput {
            title: Some("Too Big".to_owned()),
            body: "ok".to_owned(),
            metadata: Some(huge_meta),
            sample: None,
        })
        .await
        .expect_err("must reject oversized metadata");
    assert!(matches!(meta_err, DbError::InvalidArgument(_)));

    let title_err = db
        .create_note(CreateNoteInput {
            title: Some("t".repeat(MAX_TITLE_BYTES + 1)),
            body: "ok".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect_err("must reject oversized title");
    assert!(matches!(title_err, DbError::InvalidArgument(_)));

    let url_err = db
        .capture_url(CaptureUrlInput {
            source_url: format!("https://example.com/{}", "a".repeat(MAX_URL_BYTES)),
            capture_source: None,
            title: None,
        })
        .await
        .expect_err("must reject oversized url");
    assert!(matches!(url_err, DbError::InvalidArgument(_)));

    let note = db
        .create_note(CreateNoteInput {
            title: Some("Valid".to_owned()),
            body: "ok".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("valid note");
    let mut huge_patch = Map::new();
    huge_patch.insert(
        "blob".to_owned(),
        Value::String("y".repeat(MAX_METADATA_JSON_BYTES + 1)),
    );
    let patch_err = db
        .update_item(UpdateItemInput {
            id: note.detail.id,
            title: None,
            description: None,
            body: None,
            body_format: None,
            note: None,
            source_url: None,
            source_label: None,
            local_asset_path: None,
            thumbnail_path: None,
            metadata: None,
            metadata_patch: Some(huge_patch),
        })
        .await
        .expect_err("must reject oversized metadata patch");
    assert!(matches!(patch_err, DbError::InvalidArgument(_)));
}

#[tokio::test]
async fn a_permanent_delete_takes_files_and_memberships_with_it() {
    let root = tempfile::tempdir().expect("root");
    let paths = LibraryPaths::new(root.path());
    paths.ensure_dirs().expect("dirs");
    let db = LibraryDb::open(paths.database()).await.expect("open");

    // One item deleted alone, one with the Trash, one sample, and one whose
    // folder another item still points into.
    let mut ids = Vec::new();
    for title in ["alone", "trashed", "sample", "shared"] {
        let id = db
            .create_note(CreateNoteInput {
                title: Some(title.to_owned()),
                body: title.to_owned(),
                metadata: None,
                sample: Some(title == "sample"),
            })
            .await
            .expect("note")
            .detail
            .id;
        let folder = paths.item_assets_dir(&id).expect("folder");
        std::fs::create_dir_all(&folder).expect("mkdir");
        std::fs::write(folder.join("file"), title).expect("write");
        ids.push(id);
    }
    let folder = |id: &str| paths.item_assets_dir(id).expect("folder");
    let keeper = db
        .create_note(CreateNoteInput {
            title: Some("keeper".to_owned()),
            body: "keeper".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("keeper")
        .detail
        .id;
    db.conn()
        .execute_unprepared(&format!(
            "UPDATE items SET local_asset_path = 'assets/items/{}/file' WHERE id = '{keeper}'; \
             INSERT INTO space_items (space_id, item_id, added_at) VALUES ('pile', '{}', 1)",
            ids[3], ids[0]
        ))
        .await
        .expect("arrange");

    db.delete_item(&ids[0]).await.expect("delete");
    assert!(!folder(&ids[0]).exists());
    assert!(folder(&ids[1]).exists());
    let members = space_item::Entity::find()
        .all(db.conn())
        .await
        .expect("members");
    assert_eq!(members.len(), 0);

    db.set_archived(&ids[1], true).await.expect("trash");
    db.set_archived(&ids[3], true).await.expect("trash");
    assert_eq!(db.delete_archived().await.expect("empty").len(), 2);
    assert!(!folder(&ids[1]).exists());
    assert!(folder(&ids[3]).join("file").is_file());

    assert_eq!(db.remove_samples().await.expect("samples").len(), 1);
    assert!(!folder(&ids[2]).exists());
}

#[tokio::test]
async fn a_sample_the_person_wrote_on_is_not_removed_with_the_rest() {
    let db = LibraryDb::open_in_memory().await.expect("db");
    let mut ids = Vec::new();
    for title in ["read", "written on"] {
        let note = db
            .create_note(CreateNoteInput {
                title: Some(title.to_owned()),
                body: "sample".to_owned(),
                metadata: None,
                sample: Some(true),
            })
            .await
            .expect("sample");
        ids.push(note.detail.id);
    }
    db.update_item_from_user(UpdateItemInput {
        id: ids[1].clone(),
        title: None,
        description: None,
        body: None,
        body_format: None,
        note: Some("mine now".to_owned()),
        source_url: None,
        source_label: None,
        local_asset_path: None,
        thumbnail_path: None,
        metadata: None,
        metadata_patch: None,
    })
    .await
    .expect("update");

    assert_eq!(db.remove_samples().await.expect("remove"), [ids[0].clone()]);
}
