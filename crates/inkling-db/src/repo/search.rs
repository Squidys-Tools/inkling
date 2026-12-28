use crate::entities::{color, embedding, item};
use crate::repo::mapping::model_to_card;
use crate::repo::{MAX_QUERY_LIMIT, clamp_query_limit};
use crate::{DbError, LibraryDb};
use inkling_core::now_millis;
use inkling_protocol::{LibraryCard, SimilarityBy};
use sea_orm::sea_query::OnConflict;
use sea_orm::{
    ColumnTrait, ConnectionTrait, DbBackend, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
    Set, Statement,
};
use std::collections::HashMap;

/// Maximum cards returned by keystroke instant search (rule 2: capped at a screenful).
pub const INSTANT_SEARCH_LIMIT: u32 = 48;

const COLOR_FAMILIES: [&str; 12] = [
    "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink", "brown", "black",
    "white", "gray",
];

fn normalize_color_family(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim().trim_end_matches(['?', '.', ',', '!']).trim();
    if trimmed.eq_ignore_ascii_case("grey") {
        return Some("gray");
    }
    COLOR_FAMILIES
        .iter()
        .copied()
        .find(|&f| trimmed.eq_ignore_ascii_case(f))
}

/// Maximum number of search tokens included in a single FTS5 MATCH expression.
const MAX_FTS_TOKENS: usize = 32;
/// Maximum input byte length scanned when building an FTS5 MATCH expression.
const MAX_FTS_INPUT_BYTES: usize = 512;

/// Converts raw user input into a safe FTS5 prefix MATCH expression.
///
/// Enforces [`MAX_FTS_INPUT_BYTES`] and [`MAX_FTS_TOKENS`], strips stray leading/trailing
/// hyphens, drops pure-punctuation tokens, and quotes every token so FTS5 reserved
/// keywords (`AND`, `OR`, `NOT`, `NEAR`) are searched as literal text.
pub fn build_fts_query(raw: &str) -> Option<String> {
    let bounded = if raw.len() <= MAX_FTS_INPUT_BYTES {
        raw
    } else {
        &raw[..raw.floor_char_boundary(MAX_FTS_INPUT_BYTES)]
    };
    let mut out = String::new();
    let mut count = 0usize;
    for part in bounded.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-') {
        let token = part.trim().trim_matches('-');
        if token.is_empty() || !token.chars().any(char::is_alphanumeric) {
            continue;
        }
        if count == 0 {
            out.reserve(bounded.len().saturating_add(16));
        } else {
            out.push_str(" AND ");
        }
        out.push('"');
        for ch in token.chars() {
            if ch != '"' {
                out.push(ch);
            }
        }
        out.push_str("\"*");
        count += 1;
        if count == MAX_FTS_TOKENS {
            break;
        }
    }
    if count == 0 { None } else { Some(out) }
}

/// Encodes an `f32` embedding slice as little-endian bytes for SQLite `BLOB` storage.
pub fn encode_vector(values: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 4);
    for &v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// Decodes little-endian `f32` bytes back into a vector.
pub fn decode_vector(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(f32::from_le_bytes)
        .collect()
}

/// Strictly decodes a little-endian `f32` embedding blob matching `expected_dim`
/// and declared `stored_dim`, rejecting truncated/misaligned blobs and non-finite floats.
fn decode_vector_checked(bytes: &[u8], stored_dim: i32, expected_dim: usize) -> Option<Vec<f32>> {
    if expected_dim == 0 || usize::try_from(stored_dim).ok() != Some(expected_dim) {
        return None;
    }
    let expected_bytes = expected_dim.checked_mul(4)?;
    if bytes.len() != expected_bytes {
        return None;
    }
    let values = decode_vector(bytes);
    if values.len() != expected_dim || values.iter().any(|v| !v.is_finite()) {
        return None;
    }
    Some(values)
}

/// Precomputes the `f64` L2 norm of a finite non-empty slice, returning `None` if empty,
/// zero, or containing any non-finite element.
fn checked_l2_norm(values: &[f32]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sum_sq = 0.0_f64;
    for &v in values {
        if !v.is_finite() {
            return None;
        }
        let vf = f64::from(v);
        sum_sq += vf * vf;
    }
    let norm = sum_sq.sqrt();
    if !norm.is_finite() || norm <= f64::from(f32::EPSILON) {
        None
    } else {
        Some(norm)
    }
}

/// Scores cosine similarity directly between a query slice (with precomputed `query_norm`)
/// and a raw little-endian `f32` SQLite `BLOB` using `as_chunks::<4>()` without allocating
/// an intermediate `Vec<f32>`.
fn cosine_similarity_with_blob(
    query: &[f32],
    query_norm: f64,
    blob: &[u8],
    stored_dim: i32,
) -> Option<f32> {
    let expected_dim = query.len();
    if expected_dim == 0 || usize::try_from(stored_dim).ok() != Some(expected_dim) {
        return None;
    }
    let (chunks, remainder) = blob.as_chunks::<4>();
    if !remainder.is_empty() || chunks.len() != expected_dim {
        return None;
    }
    let mut dot = 0.0_f64;
    let mut norm_b_sq = 0.0_f64;
    for (&q, &chunk) in query.iter().zip(chunks) {
        let v = f32::from_le_bytes(chunk);
        if !v.is_finite() {
            return None;
        }
        let qf = f64::from(q);
        let vf = f64::from(v);
        dot += qf * vf;
        norm_b_sq += vf * vf;
    }
    let denom = query_norm * norm_b_sq.sqrt();
    if !denom.is_finite() || denom <= f64::from(f32::EPSILON) {
        return Some(0.0);
    }
    #[allow(clippy::cast_possible_truncation)]
    let sim = (dot / denom).clamp(-1.0, 1.0) as f32;
    Some(if sim.is_finite() { sim } else { 0.0 })
}

/// Computes cosine similarity in `[-1.0, 1.0]` between two equal-length finite vectors.
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len()
        || a.is_empty()
        || a.iter().any(|v| !v.is_finite())
        || b.iter().any(|v| !v.is_finite())
    {
        return 0.0;
    }
    let mut dot = 0.0_f64;
    let mut norm_a = 0.0_f64;
    let mut norm_b = 0.0_f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let xf = f64::from(x);
        let yf = f64::from(y);
        dot += xf * yf;
        norm_a += xf * xf;
        norm_b += yf * yf;
    }
    let denom = norm_a.sqrt() * norm_b.sqrt();
    if !denom.is_finite() || denom <= f64::from(f32::EPSILON) {
        return 0.0;
    }
    #[allow(clippy::cast_possible_truncation)]
    let sim = (dot / denom).clamp(-1.0, 1.0) as f32;
    if sim.is_finite() { sim } else { 0.0 }
}

/// Partially selects the top `k` highest-scoring `(id, score)` entries in `O(N + K log K)` time.
fn select_top_k(scored: &mut Vec<(String, f32)>, k: usize) {
    if k == 0 {
        scored.clear();
        return;
    }
    let cmp =
        |a: &(String, f32), b: &(String, f32)| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0));
    if scored.len() > k {
        scored.select_nth_unstable_by(k, cmp);
        scored.truncate(k);
    }
    scored.sort_unstable_by(cmp);
}

impl LibraryDb {
    /// Runs BM25-ranked FTS5 text search (with optional color-family matching when non-instant).
    pub async fn search_text(
        &self,
        query: &str,
        limit: u32,
        instant: bool,
    ) -> Result<Vec<LibraryCard>, DbError> {
        let cap = if instant {
            limit.clamp(1, INSTANT_SEARCH_LIMIT)
        } else {
            limit.clamp(1, 200)
        };
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        // Non-instant single-word color queries search `item_colors` via SeaORM.
        if !instant && let Some(family) = normalize_color_family(trimmed) {
            let color_hits = self.search_by_color(family, cap).await?;
            if !color_hits.is_empty() {
                return Ok(color_hits);
            }
        }

        let Some(fts_expr) = build_fts_query(trimmed) else {
            return Ok(Vec::new());
        };

        let stmt = Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT i.id
             FROM items_fts f
             JOIN items i ON i.rowid = f.rowid
             WHERE items_fts MATCH ?1 AND i.archived = 0
             ORDER BY bm25(items_fts, 10.0, 4.0, 2.0, 6.0, 3.0, 2.0), i.updated_at DESC
             LIMIT ?2",
            [fts_expr.into(), i64::from(cap).into()],
        );
        let rows = self.conn().query_all_raw(stmt).await?;
        let mut ids = Vec::with_capacity(rows.len());
        for row in rows {
            ids.push(row.try_get_by_index::<String>(0)?);
        }
        self.cards_by_id(&ids).await
    }

    /// Searches active items matching a named color family ordered by pixel coverage.
    pub async fn search_by_color(
        &self,
        family: &str,
        limit: u32,
    ) -> Result<Vec<LibraryCard>, DbError> {
        let hits = color::Entity::find()
            .filter(color::Column::Family.eq(family))
            .order_by_desc(color::Column::Coverage)
            .limit(clamp_query_limit(limit, MAX_QUERY_LIMIT))
            .all(self.conn())
            .await?;
        let ids: Vec<String> = hits.into_iter().map(|h| h.item_id).collect();
        let cards = self.cards_by_id(&ids).await?;
        Ok(cards.into_iter().filter(|c| !c.archived).collect())
    }

    /// Stores a color family coverage score for an item.
    pub async fn upsert_item_color(
        &self,
        item_id: &str,
        family: &str,
        coverage: f64,
    ) -> Result<(), DbError> {
        color::Entity::insert(color::ActiveModel {
            item_id: Set(item_id.to_owned()),
            family: Set(family.to_owned()),
            coverage: Set(coverage),
        })
        .on_conflict(
            OnConflict::columns([color::Column::ItemId, color::Column::Family])
                .update_column(color::Column::Coverage)
                .to_owned(),
        )
        .exec(self.conn())
        .await?;
        Ok(())
    }

    /// Active items with no text vector from `model`, or whose content changed since it
    /// was made, newest first, each with the `updated_at` its next vector answers.
    ///
    /// Asking the table what is missing covers every way an item is written, so no
    /// capture, edit or import path has to remember to queue an embedding.
    pub async fn items_awaiting_embedding(
        &self,
        model: &str,
        limit: u32,
    ) -> Result<Vec<(String, i64)>, DbError> {
        let stmt = Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT i.id, i.updated_at
             FROM items i
             LEFT JOIN item_embeddings e
               ON e.item_id = i.id AND e.kind = 'text' AND e.model = ?1
             WHERE i.archived = 0 AND (e.item_id IS NULL OR e.created_at <> i.updated_at)
             ORDER BY i.updated_at DESC
             LIMIT ?2",
            [model.into(), i64::from(limit).into()],
        );
        let rows = self.conn().query_all_raw(stmt).await?;
        rows.iter()
            .map(|row| {
                Ok((
                    row.try_get_by_index::<String>(0)?,
                    row.try_get_by_index::<i64>(1)?,
                ))
            })
            .collect()
    }

    /// Upserts a normalized text or image embedding vector for an item.
    pub async fn upsert_embedding(
        &self,
        item_id: &str,
        by: SimilarityBy,
        model: &str,
        vector: &[f32],
    ) -> Result<(), DbError> {
        self.upsert_embedding_at(item_id, by, model, vector, now_millis())
            .await
    }

    /// Like [`Self::upsert_embedding`], recording the item's `updated_at` that the vector
    /// was made from, so [`Self::items_awaiting_embedding`] sees any later change.
    pub async fn upsert_embedding_at(
        &self,
        item_id: &str,
        by: SimilarityBy,
        model: &str,
        vector: &[f32],
        source_updated_at: i64,
    ) -> Result<(), DbError> {
        let kind = match by {
            SimilarityBy::Text => "text",
            SimilarityBy::Image => "image",
        };
        let dim = i32::try_from(vector.len())
            .map_err(|_| DbError::InvalidArgument("embedding dimension overflow".to_owned()))?;
        embedding::Entity::insert(embedding::ActiveModel {
            item_id: Set(item_id.to_owned()),
            kind: Set(kind.to_owned()),
            model: Set(model.to_owned()),
            dimension: Set(dim),
            vector: Set(encode_vector(vector)),
            created_at: Set(source_updated_at),
        })
        .on_conflict(
            OnConflict::columns([embedding::Column::ItemId, embedding::Column::Kind])
                .update_columns([
                    embedding::Column::Model,
                    embedding::Column::Dimension,
                    embedding::Column::Vector,
                    embedding::Column::CreatedAt,
                ])
                .to_owned(),
        )
        .exec(self.conn())
        .await?;
        Ok(())
    }

    /// Finds the most similar active items to `item_id` using cosine similarity over stored embeddings.
    pub async fn similar_items(
        &self,
        item_id: &str,
        by: SimilarityBy,
        limit: u32,
    ) -> Result<Vec<LibraryCard>, DbError> {
        let kind = match by {
            SimilarityBy::Text => "text",
            SimilarityBy::Image => "image",
        };
        let Some(anchor) = embedding::Entity::find_by_id((item_id.to_owned(), kind.to_owned()))
            .one(self.conn())
            .await?
        else {
            return Ok(Vec::new());
        };
        let Ok(expected_dim) = usize::try_from(anchor.dimension) else {
            return Ok(Vec::new());
        };
        let Some(anchor_vec) =
            decode_vector_checked(&anchor.vector, anchor.dimension, expected_dim)
        else {
            return Ok(Vec::new());
        };
        let Some(anchor_norm) = checked_l2_norm(&anchor_vec) else {
            return Ok(Vec::new());
        };
        let candidates = embedding::Entity::find()
            .filter(embedding::Column::Kind.eq(kind))
            .filter(embedding::Column::Model.eq(&anchor.model))
            .filter(embedding::Column::ItemId.ne(item_id))
            .all(self.conn())
            .await?;

        let mut scored: Vec<(String, f32)> = Vec::with_capacity(candidates.len());
        for row in candidates {
            if let Some(score) =
                cosine_similarity_with_blob(&anchor_vec, anchor_norm, &row.vector, row.dimension)
                && score > 0.0
            {
                scored.push((row.item_id, score));
            }
        }
        let k = usize::try_from(limit.clamp(1, 100)).unwrap_or(10);
        select_top_k(&mut scored, k);

        let ids: Vec<String> = scored.into_iter().map(|(id, _)| id).collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let active_rows = item::Entity::find()
            .filter(item::Column::Archived.eq(0))
            .filter(item::Column::Id.is_in(ids.iter().map(String::as_str)))
            .all(self.conn())
            .await?;
        let mut by_id: HashMap<String, LibraryCard> = HashMap::with_capacity(active_rows.len());
        for row in active_rows {
            let card = model_to_card(row);
            by_id.insert(card.id.clone(), card);
        }
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(card) = by_id.remove(&id) {
                out.push(card);
            }
        }
        Ok(out)
    }

    /// Ranks active items by cosine similarity against a query embedding vector from
    /// `model`, leaving out anything below `floor`.
    ///
    /// Skips stored rows whose embedding blob is truncated/misaligned, has a mismatched
    /// dimensionality, or contains non-finite floats.
    pub async fn search_by_vector(
        &self,
        query_vec: &[f32],
        by: SimilarityBy,
        model: &str,
        floor: f32,
        limit: u32,
    ) -> Result<Vec<LibraryCard>, DbError> {
        let Some(query_norm) = checked_l2_norm(query_vec) else {
            return Ok(Vec::new());
        };
        let kind = match by {
            SimilarityBy::Text => "text",
            SimilarityBy::Image => "image",
        };
        let candidates = embedding::Entity::find()
            .filter(embedding::Column::Kind.eq(kind))
            .filter(embedding::Column::Model.eq(model))
            .all(self.conn())
            .await?;
        let mut scored: Vec<(String, f32)> = Vec::with_capacity(candidates.len());
        for row in candidates {
            if let Some(score) =
                cosine_similarity_with_blob(query_vec, query_norm, &row.vector, row.dimension)
                && score > 0.0
                && score >= floor
            {
                scored.push((row.item_id, score));
            }
        }
        let k = usize::try_from(limit.clamp(1, 200)).unwrap_or(20);
        select_top_k(&mut scored, k);

        let ids: Vec<String> = scored.into_iter().map(|(id, _)| id).collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let active_rows = item::Entity::find()
            .filter(item::Column::Archived.eq(0))
            .filter(item::Column::Id.is_in(ids.iter().map(String::as_str)))
            .all(self.conn())
            .await?;
        let mut by_id: HashMap<String, LibraryCard> = HashMap::with_capacity(active_rows.len());
        for row in active_rows {
            let card = model_to_card(row);
            by_id.insert(card.id.clone(), card);
        }
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(card) = by_id.remove(&id) {
                out.push(card);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_protocol::rpc::CreateNoteInput;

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
}
