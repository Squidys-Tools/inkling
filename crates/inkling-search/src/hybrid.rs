use crate::colors::{self, ColorQuery};
use crate::photos;
use crate::query::{INSTANT_SEARCH_LIMIT, MAX_FTS_QUERY_BYTES, parse_query, truncate_query_bytes};
use inkling_ai::{Embedder, rrf_fuse};
use inkling_db::{DbError, LibraryDb};
use inkling_protocol::{LibraryCard, SimilarityBy};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SearchError {
    #[error("database search failed: {0}")]
    Db(#[from] DbError),
    #[error("embedding failed: {0}")]
    Ai(#[from] inkling_ai::AiError),
}

#[derive(Debug, Clone)]
pub struct SearchOptions {
    pub limit: u32,
    pub semantic: bool,
    pub instant: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            limit: INSTANT_SEARCH_LIMIT,
            semantic: true,
            instant: false,
        }
    }
}

/// Runs Inkling's unified search pipeline:
/// - `instant: true` -> fast FTS5 BM25 only, capped at `INSTANT_SEARCH_LIMIT` (48), zero embeddings.
/// - Color keyword -> dominant color family lookup + FTS5 fusion.
/// - Full semantic -> FTS5 BM25 + dense vector similarity merged via Reciprocal Rank Fusion (RRF),
///   then photos that show what was asked for, after the matches by their words.
///
/// # Errors
/// Returns [`SearchError`] on database or embedder failure.
pub async fn search_library(
    db: &LibraryDb,
    embedder: Option<&Arc<dyn Embedder>>,
    raw_query: &str,
    opts: &SearchOptions,
) -> Result<Vec<LibraryCard>, SearchError> {
    if opts.instant {
        return search_words(db, embedder, raw_query, opts).await;
    }
    let asked = ColorQuery::read(raw_query);
    let cap = opts.limit.clamp(1, 200);
    let found = search_words(db, embedder, asked.words(raw_query), opts).await?;
    let found = with_photos(db, embedder, raw_query, opts, found).await?;
    Ok(colors::rank(db, found, &asked, cap).await?)
}

/// `found`, then photos that show what was asked for.
async fn with_photos(
    db: &LibraryDb,
    embedder: Option<&Arc<dyn Embedder>>,
    raw_query: &str,
    opts: &SearchOptions,
    mut found: Vec<LibraryCard>,
) -> Result<Vec<LibraryCard>, SearchError> {
    let Some(model) = embedder.filter(|_| opts.semantic) else {
        return Ok(found);
    };
    let cap = usize::try_from(opts.limit.clamp(1, 200)).unwrap_or(200);
    if found.len() >= cap || parse_query(raw_query).normalized.is_empty() {
        return Ok(found);
    }
    let shown: HashSet<&str> = found.iter().map(|card| card.id.as_str()).collect();
    let query = truncate_query_bytes(raw_query.trim(), MAX_FTS_QUERY_BYTES);
    let photos: Vec<String> = photos::showing(db, model, query)
        .await?
        .into_iter()
        .filter(|id| !shown.contains(id.as_str()))
        .take(cap - found.len())
        .collect();
    found.extend(db.cards_in_order(&photos).await?);
    Ok(found)
}

/// [`search_library`] by what items say, without looking at photos.
pub(crate) async fn search_words(
    db: &LibraryDb,
    embedder: Option<&Arc<dyn Embedder>>,
    raw_query: &str,
    opts: &SearchOptions,
) -> Result<Vec<LibraryCard>, SearchError> {
    if raw_query
        .trim()
        .trim_end_matches(['?', '.', ',', '!'])
        .trim()
        .is_empty()
    {
        return Ok(Vec::new());
    }
    let parsed = parse_query(raw_query);
    if parsed.normalized.is_empty() {
        return Ok(Vec::new());
    }

    let cap = if opts.instant {
        opts.limit.clamp(1, INSTANT_SEARCH_LIMIT)
    } else {
        opts.limit.clamp(1, 200)
    };

    if opts.instant {
        return Ok(dedupe_cards(
            db.search_text(&parsed.normalized, cap, true).await?,
        ));
    }

    let lexical = dedupe_cards(db.search_text(&parsed.normalized, cap, false).await?);
    if !opts.semantic {
        return Ok(lexical);
    }
    let Some(model) = embedder.filter(|model| model.is_ready()) else {
        return Ok(lexical);
    };

    // The model reads the words as typed; the FTS sanitizer drops some of them.
    let query = truncate_query_bytes(raw_query.trim(), MAX_FTS_QUERY_BYTES).to_owned();
    let worker = Arc::clone(model);
    let Ok(Ok(query_vec)) = tokio::task::spawn_blocking(move || worker.embed_query(&query)).await
    else {
        // Quiet intelligence invariant: silently fall back to lexical search if AI fails.
        return Ok(lexical);
    };

    // Score against stored embeddings if any exist, retaining hydrated cards directly
    // to avoid a second database round-trip after RRF fusion.
    let semantic_cards = db
        .search_by_vector(
            &query_vec,
            SimilarityBy::Text,
            model.model_id(),
            model.similarity_floor(),
            cap,
        )
        .await?;
    if semantic_cards.is_empty() {
        return Ok(lexical);
    }

    let mut lexical_ids = Vec::with_capacity(lexical.len());
    let mut semantic_ids = Vec::with_capacity(semantic_cards.len());
    let mut by_id: HashMap<String, LibraryCard> =
        HashMap::with_capacity(lexical.len().saturating_add(semantic_cards.len()));

    for card in lexical {
        lexical_ids.push(card.id.clone());
        by_id.insert(card.id.clone(), card);
    }
    for card in semantic_cards {
        semantic_ids.push(card.id.clone());
        by_id.entry(card.id.clone()).or_insert(card);
    }

    let fused = rrf_fuse(&[(1.2, &lexical_ids), (1.0, &semantic_ids)], cap as usize);
    let mut out = Vec::with_capacity(fused.len());
    for (id, _) in fused {
        if let Some(card) = by_id.remove(&id) {
            out.push(card);
        }
    }
    Ok(out)
}

fn dedupe_cards(cards: Vec<LibraryCard>) -> Vec<LibraryCard> {
    if cards.len() <= 1 {
        return cards;
    }
    let mut seen = HashSet::with_capacity(cards.len());
    let mut out = Vec::with_capacity(cards.len());
    for card in cards {
        if seen.insert(card.id.clone()) {
            out.push(card);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_ai::HashingEmbedder;
    use inkling_protocol::rpc::CreateNoteInput;

    #[tokio::test]
    async fn zero_limit_clamps_to_one_and_deduplicates_results() {
        let db = LibraryDb::open_in_memory().await.expect("open db");
        let n1 = db
            .create_note(CreateNoteInput {
                title: Some("Ceramics guide".to_owned()),
                body: "Porcelain glaze notes".to_owned(),
                metadata: None,
                sample: Some(false),
            })
            .await
            .expect("n1");
        let _n2 = db
            .create_note(CreateNoteInput {
                title: Some("Ceramics studio".to_owned()),
                body: "More porcelain kiln firing notes".to_owned(),
                metadata: None,
                sample: Some(false),
            })
            .await
            .expect("n2");

        let embedder: Arc<dyn Embedder> = Arc::new(HashingEmbedder::default());
        let vec = embedder.embed("porcelain").expect("embed");
        db.upsert_embedding(&n1.detail.id, SimilarityBy::Text, embedder.model_id(), &vec)
            .await
            .expect("upsert");

        let instant_hits = search_library(
            &db,
            Some(&embedder),
            "porcelain",
            &SearchOptions {
                limit: 0,
                semantic: false,
                instant: true,
            },
        )
        .await
        .expect("instant search");
        assert_eq!(instant_hits.len(), 1);

        let hybrid_hits = search_library(
            &db,
            Some(&embedder),
            "porcelain",
            &SearchOptions {
                limit: 10,
                semantic: true,
                instant: false,
            },
        )
        .await
        .expect("hybrid search");
        let unique_ids: HashSet<&str> = hybrid_hits.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(unique_ids.len(), hybrid_hits.len());
        assert_eq!(hybrid_hits.len(), 2);

        // Verify dedupe_cards directly removes duplicates while preserving order.
        let duped = vec![
            hybrid_hits[0].clone(),
            hybrid_hits[0].clone(),
            hybrid_hits[1].clone(),
        ];
        let deduped = dedupe_cards(duped);
        assert_eq!(deduped.len(), 2);
        assert_eq!(deduped[0].id, hybrid_hits[0].id);
        assert_eq!(deduped[1].id, hybrid_hits[1].id);
    }

    #[tokio::test]
    async fn hybrid_search_retains_semantic_only_hits_without_second_hydration() {
        let db = LibraryDb::open_in_memory().await.expect("open db");
        let lex_only = db
            .create_note(CreateNoteInput {
                title: Some("Kiln firing".to_owned()),
                body: "Stoneware pottery temperature guide".to_owned(),
                metadata: None,
                sample: Some(false),
            })
            .await
            .expect("lex");
        let sem_only = db
            .create_note(CreateNoteInput {
                title: Some("Unrelated title".to_owned()),
                body: "Zero lexical overlap here".to_owned(),
                metadata: None,
                sample: Some(false),
            })
            .await
            .expect("sem");

        let embedder: Arc<dyn Embedder> = Arc::new(HashingEmbedder::default());
        let query_vec = embedder.embed("stoneware").expect("embed");
        db.upsert_embedding(
            &sem_only.detail.id,
            SimilarityBy::Text,
            embedder.model_id(),
            &query_vec,
        )
        .await
        .expect("upsert");

        let hits = search_library(
            &db,
            Some(&embedder),
            "stoneware",
            &SearchOptions {
                limit: 10,
                semantic: true,
                instant: false,
            },
        )
        .await
        .expect("hybrid");
        let ids: Vec<&str> = hits.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids.len(), 2);
        assert!(ids.contains(&lex_only.detail.id.as_str()));
        assert!(ids.contains(&sem_only.detail.id.as_str()));
    }

    #[tokio::test]
    async fn empty_whitespace_and_punctuation_queries_short_circuit_cleanly() {
        let db = LibraryDb::open_in_memory().await.expect("open db");
        db.create_note(CreateNoteInput {
            title: Some("Sample".to_owned()),
            body: "searchable text".to_owned(),
            metadata: None,
            sample: Some(false),
        })
        .await
        .expect("note");

        let embedder: Arc<dyn Embedder> = Arc::new(HashingEmbedder::default());
        for query in [
            "", "   ", "	
 ", "?!.,", "  ???  ",
        ] {
            for instant in [false, true] {
                let hits = search_library(
                    &db,
                    Some(&embedder),
                    query,
                    &SearchOptions {
                        limit: 20,
                        semantic: true,
                        instant,
                    },
                )
                .await
                .expect("empty query");
                assert_eq!(hits.len(), 0, "query={query:?} instant={instant}");
            }
        }
        assert_eq!(dedupe_cards(Vec::new()).len(), 0);
    }
}
