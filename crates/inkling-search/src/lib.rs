//! Unified Inkling search orchestrator combining instant BM25 FTS5 queries,
//! visual color-family lookup, and dense vector Reciprocal Rank Fusion (RRF).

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

    #[tokio::test]
    async fn instant_search_skips_color_family_and_returns_fts_hits() {
        let db = LibraryDb::open_in_memory().await.expect("open db");
        db.create_note(CreateNoteInput {
            title: Some("Blue ocean ceramics".to_owned()),
            body: "Hand-thrown porcelain bowls in cobalt glaze.".to_owned(),
            metadata: None,
            sample: Some(false),
        })
        .await
        .expect("create note");

        let parsed = parse_query("blue", true);
        assert!(parsed.color_family.is_none());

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
