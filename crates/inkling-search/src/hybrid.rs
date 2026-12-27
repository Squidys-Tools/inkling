use crate::query::{INSTANT_SEARCH_LIMIT, parse_query};
use inkling_ai::{Embedder, rrf_fuse};
use inkling_db::{DbError, LibraryDb};
use inkling_protocol::{LibraryCard, SimilarityBy};
use std::collections::HashMap;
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
/// - Full semantic -> FTS5 BM25 + dense vector similarity merged via Reciprocal Rank Fusion (RRF).
///
/// # Errors
/// Returns [`SearchError`] on database or embedder failure.
pub async fn search_library(
    db: &LibraryDb,
    embedder: Option<&dyn Embedder>,
    raw_query: &str,
    opts: &SearchOptions,
) -> Result<Vec<LibraryCard>, SearchError> {
    let parsed = parse_query(raw_query, opts.instant);
    if parsed.normalized.is_empty() {
        return Ok(Vec::new());
    }

    let cap = if opts.instant {
        opts.limit.min(INSTANT_SEARCH_LIMIT)
    } else {
        opts.limit.clamp(1, 200)
    };

    if opts.instant {
        return Ok(db.search_text(&parsed.normalized, cap, true).await?);
    }

    if let Some(color) = parsed.color_family {
        let by_color = db.search_by_color(color, cap).await?;
        if !by_color.is_empty() {
            return Ok(by_color);
        }
    }

    let lexical = db.search_text(&parsed.normalized, cap, false).await?;
    if !opts.semantic {
        return Ok(lexical);
    }
    let Some(model) = embedder else {
        return Ok(lexical);
    };

    let Ok(query_vec) = model.embed(&parsed.normalized) else {
        // Quiet intelligence invariant: silently fall back to lexical search if AI fails.
        return Ok(lexical);
    };

    let lexical_ids: Vec<String> = lexical.iter().map(|c| c.id.clone()).collect();
    let mut by_id: HashMap<String, LibraryCard> =
        lexical.into_iter().map(|c| (c.id.clone(), c)).collect();

    // Score against stored embeddings if any exist.
    let semantic_ids = rank_stored_vectors(db, &query_vec, cap).await?;
    if semantic_ids.is_empty() {
        return Ok(lexical_ids
            .into_iter()
            .filter_map(|id| by_id.remove(&id))
            .collect());
    }

    let fused = rrf_fuse(&[(1.2, &lexical_ids), (1.0, &semantic_ids)], cap as usize);
    let missing_ids: Vec<String> = fused
        .iter()
        .map(|(id, _)| id.clone())
        .filter(|id| !by_id.contains_key(id))
        .collect();
    if !missing_ids.is_empty() {
        for card in db.cards_by_id(&missing_ids).await? {
            by_id.insert(card.id.clone(), card);
        }
    }

    Ok(fused
        .into_iter()
        .filter_map(|(id, _)| by_id.remove(&id))
        .collect())
}

async fn rank_stored_vectors(
    db: &LibraryDb,
    query_vec: &[f32],
    limit: u32,
) -> Result<Vec<String>, DbError> {
    let cards = db
        .search_by_vector(query_vec, SimilarityBy::Text, limit)
        .await?;
    Ok(cards.into_iter().map(|c| c.id).collect())
}
