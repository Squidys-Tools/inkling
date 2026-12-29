use super::vectors::*;
use super::*;
use crate::repo::items::NewImportedLink;
use inkling_protocol::rpc::CreateNoteInput;
use inkling_protocol::{ImportedFrom, SimilarityBy};

#[test]
fn fts_query_sanitizes_operators_and_quotes() {
    assert_eq!(
        build_fts_query("rust \"async\" OR (NOT) foo").as_deref(),
        Some("\"rust\"* AND \"async\"* AND \"OR\"* AND \"NOT\"* AND \"foo\"*")
    );
    assert_eq!(build_fts_query("   ***   "), None);
}

#[tokio::test]
async fn fts_color_and_vector_similarity_search_work() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    let n1 = db
        .create_note(CreateNoteInput {
            title: Some("Rust Architecture".to_owned()),
            body: "SeaORM typed migrations".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("n1");
    let n2 = db
        .create_note(CreateNoteInput {
            title: Some("TypeScript Client".to_owned()),
            body: "StyleX virtualized grid".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("n2");

    let fts_hits = db.search_text("migrat", 10, true).await.expect("fts");
    assert_eq!(fts_hits.len(), 1);
    assert_eq!(fts_hits[0].id, n1.detail.id);

    db.upsert_item_color(&n2.detail.id, "blue", 0.72)
        .await
        .expect("color");
    let color_hits = db
        .search_text("blue", 10, false)
        .await
        .expect("color search");
    assert_eq!(color_hits.len(), 1);
    assert_eq!(color_hits[0].id, n2.detail.id);

    db.upsert_embedding(&n1.detail.id, SimilarityBy::Text, "nomic", &[1.0, 0.0])
        .await
        .expect("emb1");
    db.upsert_embedding(&n2.detail.id, SimilarityBy::Text, "nomic", &[0.9, 0.1])
        .await
        .expect("emb2");
    let sim = db
        .similar_items(&n1.detail.id, SimilarityBy::Text, 5)
        .await
        .expect("sim");
    assert_eq!(sim.len(), 1);
    assert_eq!(sim[0].id, n2.detail.id);
}

#[tokio::test]
async fn instant_limit_is_48_and_grey_alias_matches_gray_items() {
    assert_eq!(INSTANT_SEARCH_LIMIT, 48);

    let db = LibraryDb::open_in_memory().await.expect("open");
    let item = db
        .create_note(CreateNoteInput {
            title: Some("Concrete study".to_owned()),
            body: "Brutalist architecture".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("create");
    db.upsert_item_color(&item.detail.id, "gray", 0.85)
        .await
        .expect("color");

    let hits = db
        .search_text("grey", 10, false)
        .await
        .expect("grey search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, item.detail.id);
}

#[test]
fn fts_query_handles_punctuation_hyphens_keywords_and_token_cap() {
    assert_eq!(build_fts_query(""), None);
    assert_eq!(build_fts_query("--- ___ ---"), None);
    assert_eq!(build_fts_query("?!.,;:@#$%^&*()"), None);
    assert_eq!(
        build_fts_query("-rust- --async-io--").as_deref(),
        Some("\"rust\"* AND \"async-io\"*")
    );
    assert_eq!(
        build_fts_query("AND OR NOT NEAR").as_deref(),
        Some("\"AND\"* AND \"OR\"* AND \"NOT\"* AND \"NEAR\"*")
    );

    let many = (0..64)
        .map(|i| format!("tok{i}"))
        .collect::<Vec<_>>()
        .join(" ");
    let built = build_fts_query(&many).expect("capped");
    assert_eq!(built.split(" AND ").count(), MAX_FTS_TOKENS);
}

#[tokio::test]
async fn search_text_executes_reserved_keywords_and_hyphens_safely() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    let hits = db
        .search_text("NOT NEAR AND OR ---", 10, true)
        .await
        .expect("safe fts query");
    assert_eq!(hits.len(), 0);
    let punct = db
        .search_text("---- !!!", 10, true)
        .await
        .expect("pure punctuation");
    assert_eq!(punct.len(), 0);
}

#[tokio::test]
async fn search_by_vector_skips_malformed_and_mismatched_dimension_blobs() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    let good = db
        .create_note(CreateNoteInput {
            title: Some("Good".to_owned()),
            body: "valid embedding".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("good");
    let wrong_dim = db
        .create_note(CreateNoteInput {
            title: Some("WrongDim".to_owned()),
            body: "mismatched dimension".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("wrong_dim");
    let malformed = db
        .create_note(CreateNoteInput {
            title: Some("Malformed".to_owned()),
            body: "corrupt trailing byte".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("malformed");
    let nan_item = db
        .create_note(CreateNoteInput {
            title: Some("NaN".to_owned()),
            body: "non-finite floats".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("nan_item");

    db.upsert_embedding(&good.detail.id, SimilarityBy::Text, "m", &[1.0, 0.0])
        .await
        .expect("good emb");
    db.upsert_embedding(
        &wrong_dim.detail.id,
        SimilarityBy::Text,
        "m",
        &[1.0, 0.0, 0.0],
    )
    .await
    .expect("wrong dim emb");
    db.upsert_embedding(
        &nan_item.detail.id,
        SimilarityBy::Text,
        "m",
        &[f32::NAN, 1.0],
    )
    .await
    .expect("nan emb");

    // Store a 9-byte blob (2 floats + 1 corrupt trailing byte) with declared dimension 2.
    let mut corrupt_blob = encode_vector(&[1.0, 0.0]);
    corrupt_blob.push(0xFF);
    db.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "INSERT INTO item_embeddings (item_id, kind, model, dimension, vector, created_at) VALUES (?1, 'text', 'm', 2, ?2, 1)",
            [malformed.detail.id.clone().into(), corrupt_blob.into()],
        ))
        .await
        .expect("insert corrupt blob");

    let hits = db
        .search_by_vector(&[1.0, 0.0], SimilarityBy::Text, "m", 0.0, 10)
        .await
        .expect("vector search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, good.detail.id);

    // Empty or non-finite query vectors return empty safely.
    assert_eq!(
        db.search_by_vector(&[], SimilarityBy::Text, "m", 0.0, 10)
            .await
            .expect("empty query")
            .len(),
        0
    );
    assert_eq!(
        db.search_by_vector(&[f32::NAN, 0.0], SimilarityBy::Text, "m", 0.0, 10)
            .await
            .expect("nan query")
            .len(),
        0
    );
}

#[tokio::test]
async fn search_by_vector_partial_selection_returns_exact_top_k_order() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    let angles: [f32; 6] = [0.1, 0.9, 0.4, 1.0, 0.7, 0.2];
    let mut ids = Vec::with_capacity(angles.len());
    for (idx, &x) in angles.iter().enumerate() {
        let note = db
            .create_note(CreateNoteInput {
                title: Some(format!("Doc {idx}")),
                body: "vec".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");
        let y = (1.0 - x * x).sqrt();
        db.upsert_embedding(&note.detail.id, SimilarityBy::Text, "m", &[x, y])
            .await
            .expect("emb");
        ids.push(note.detail.id);
    }

    let top3 = db
        .search_by_vector(&[1.0, 0.0], SimilarityBy::Text, "m", 0.0, 3)
        .await
        .expect("top3");
    let got: Vec<&str> = top3.iter().map(|c| c.id.as_str()).collect();
    // Descending x: idx 3 (1.0), idx 1 (0.9), idx 4 (0.7)
    assert_eq!(got, vec![ids[3].as_str(), ids[1].as_str(), ids[4].as_str()]);
}

#[test]
fn zero_alloc_blob_cosine_matches_decoded_cosine_and_rejects_bad_blobs() {
    let query = [0.6_f32, 0.8_f32, 0.0_f32];
    let target = [0.8_f32, 0.6_f32, 0.0_f32];
    let norm = checked_l2_norm(&query).expect("norm");
    let blob = encode_vector(&target);

    let direct = cosine_similarity_with_blob(&query, norm, &blob, 3).expect("direct");
    let ref_sim = cosine_similarity(&query, &target);
    assert!((direct - ref_sim).abs() < 1e-6);

    // Wrong declared dim, truncated/trailing byte, and non-finite payload are rejected.
    assert_eq!(cosine_similarity_with_blob(&query, norm, &blob, 2), None);
    let mut bad_len = blob.clone();
    bad_len.push(0);
    assert_eq!(cosine_similarity_with_blob(&query, norm, &bad_len, 3), None);
    let nan_blob = encode_vector(&[f32::NAN, 1.0, 0.0]);
    assert_eq!(
        cosine_similarity_with_blob(&query, norm, &nan_blob, 3),
        None
    );
    let zero_blob = encode_vector(&[0.0, 0.0, 0.0]);
    assert_eq!(
        cosine_similarity_with_blob(&query, norm, &zero_blob, 3),
        Some(0.0)
    );
}

#[tokio::test]
async fn an_imported_link_is_found_by_its_tags_folder_and_note() {
    let db = LibraryDb::open_in_memory().await.expect("open");
    // A library from before the index held these words.
    db.conn()
        .execute_unprepared(
            "DROP TRIGGER items_au; DROP TRIGGER items_ad; DROP TRIGGER items_ai;
             DROP TABLE items_fts;
             CREATE VIRTUAL TABLE items_fts USING fts5(
                 title, description, body, note, ocr_text, source_label);",
        )
        .await
        .expect("old index");
    let link = NewImportedLink {
        id: "imported-1".to_owned(),
        url: "https://example.com/stew".to_owned(),
        title: Some("Stew".to_owned()),
        saved_at: 1,
        imported: ImportedFrom {
            from: "Pocket".to_owned(),
            tags: vec!["midwinter".to_owned()],
            folder: vec!["Suppers".to_owned()],
            note: Some("Ask Gran about dumplings".to_owned()),
            ..ImportedFrom::default()
        },
    };
    let mut saved = db.saved_pages().await.expect("saved");
    assert!(db.import_url(link, &mut saved).await.expect("import"));
    crate::search_index::ensure(db.conn())
        .await
        .expect("rebuild");

    let found = async |words: &str| {
        db.search_text(words, 10, true)
            .await
            .expect("search")
            .into_iter()
            .map(|card| card.id)
            .collect::<Vec<_>>()
    };
    for words in ["midwinter", "suppers", "dumplings", "stew midwin"] {
        assert_eq!(found(words).await, ["imported-1"], "{words}");
    }
    assert_eq!(found("Pocket").await, [] as [String; 0]);

    // The index follows its item as it changes and goes.
    db.conn()
        .execute_unprepared("UPDATE items SET title = 'Broth' WHERE id = 'imported-1';")
        .await
        .expect("rename");
    assert_eq!(found("stew").await, [] as [String; 0]);
    assert_eq!(found("broth dumplings").await, ["imported-1"]);
    db.conn()
        .execute_unprepared("DELETE FROM items WHERE id = 'imported-1';")
        .await
        .expect("delete");
    assert_eq!(found("broth").await, [] as [String; 0]);
}
