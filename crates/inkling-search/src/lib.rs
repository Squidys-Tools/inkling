//! Unified Inkling search orchestrator combining instant BM25 FTS5 queries,
//! color words, and dense vector Reciprocal Rank Fusion (RRF).

mod colors;
pub mod hybrid;
mod photos;
pub mod query;
pub mod spaces;
pub mod subjects;

pub use hybrid::{SearchError, SearchOptions, search_library};
pub use query::{
    COLOR_FAMILIES, INSTANT_SEARCH_LIMIT, MAX_FTS_QUERY_BYTES, MAX_FTS_QUERY_TOKENS, ParsedQuery,
    parse_query, truncate_query_bytes,
};
pub use spaces::{shuffle, space_page};

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_ai::{Embedder, HashingEmbedder};
    use inkling_db::LibraryDb;
    use inkling_protocol::rpc::CreateNoteInput;
    use std::sync::Arc;

    #[test]
    fn instant_limit_matches_ui_contract() {
        assert_eq!(INSTANT_SEARCH_LIMIT, 48);
    }

    async fn note(db: &LibraryDb, title: &str, colors: &[(&str, f64)]) -> String {
        let id = db
            .create_note(CreateNoteInput {
                title: Some(title.to_owned()),
                body: String::new(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note")
            .detail
            .id;
        for &(family, coverage) in colors {
            db.upsert_item_color(&id, family, coverage)
                .await
                .expect("color");
        }
        id
    }

    async fn found(db: &LibraryDb, query: &str) -> Vec<String> {
        let options = SearchOptions {
            limit: 20,
            semantic: false,
            instant: false,
        };
        search_library(db, None, query, &options)
            .await
            .expect("search")
            .into_iter()
            .map(|card| card.title.unwrap_or_default())
            .collect()
    }

    #[tokio::test]
    async fn color_words_rank_what_matches_and_bring_in_what_only_shows_them() {
        let db = LibraryDb::open_in_memory().await.expect("open db");
        note(&db, "Blue car", &[("blue", 0.5)]).await;
        note(&db, "Car at dusk", &[("red", 0.3), ("gray", 0.4)]).await;
        note(&db, "Poster", &[("red", 0.6)]).await;
        note(&db, "Faint", &[("red", 0.02)]).await;
        note(&db, "Scarlet ideas", &[]).await;

        // The other words still pick the matches; color only orders them.
        assert_eq!(found(&db, "red car").await, ["Car at dusk", "Blue car"]);
        // Only colors: a card naming it, then the images showing it, most first.
        let red = found(&db, "scarlet").await;
        assert_eq!(red, ["Scarlet ideas", "Poster", "Car at dusk"]);
        assert_eq!(found(&db, "red and grey").await[0], "Car at dusk");
    }

    #[tokio::test]
    async fn instant_search_skips_colors_and_returns_fts_hits() {
        let db = LibraryDb::open_in_memory().await.expect("open db");
        db.create_note(CreateNoteInput {
            title: Some("Blue ocean ceramics".to_owned()),
            body: "Hand-thrown porcelain bowls in cobalt glaze.".to_owned(),
            metadata: None,
            sample: Some(false),
        })
        .await
        .expect("create note");

        let hits = search_library(
            &db,
            Some(&(Arc::new(HashingEmbedder::default()) as Arc<dyn Embedder>)),
            "porcelain",
            &SearchOptions {
                limit: 100,
                semantic: true,
                instant: true,
            },
        )
        .await
        .expect("instant search");
        assert_eq!(hits.len(), 1);
    }

    #[tokio::test]
    async fn adversarial_fts5_column_and_boolean_injections_execute_safely() {
        let db = LibraryDb::open_in_memory().await.expect("open db");
        db.create_note(CreateNoteInput {
            title: Some("Porcelain glaze".to_owned()),
            body: "Cobalt oxide stoneware notes".to_owned(),
            metadata: None,
            sample: Some(false),
        })
        .await
        .expect("create note");

        for hostile in [
            "nonexistent_column:porcelain",
            "{title body}:porcelain",
            "porcelain OR 1=1",
            "NOT porcelain",
            "porcelain NEAR/3 glaze",
            "\"unclosed quote*",
            "^^^:::***()",
            "AND OR NOT NEAR",
        ] {
            let res = search_library(
                &db,
                None,
                hostile,
                &SearchOptions {
                    limit: 10,
                    semantic: false,
                    instant: false,
                },
            )
            .await;
            assert!(
                res.is_ok(),
                "hostile FTS5 query errored: {hostile:?} -> {res:?}"
            );
        }
    }
}
