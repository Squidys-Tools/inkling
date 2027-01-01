use crate::entities::{embedding, item};
use crate::repo::mapping::model_to_card;
use crate::{DbError, LibraryDb};
use inkling_core::now_millis;
use inkling_protocol::{LibraryCard, SimilarityBy};
use sea_orm::sea_query::OnConflict;
use sea_orm::{ColumnTrait, ConnectionTrait, DbBackend, EntityTrait, QueryFilter, Set, Statement};
use std::collections::HashMap;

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
pub(super) fn checked_l2_norm(values: &[f32]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let (chunks, rem) = values.as_chunks::<4>();
    let mut lanes = [0.0_f64; 4];
    for chunk in chunks {
        for lane in 0..4 {
            let vf = f64::from(chunk[lane]);
            lanes[lane] += vf * vf;
        }
    }
    let mut sum_sq = (lanes[0] + lanes[1]) + (lanes[2] + lanes[3]);
    for &v in rem {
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
pub(super) fn cosine_similarity_with_blob(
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
    let (q_quads, q_rem) = query.as_chunks::<4>();
    let (b_quads, b_rem) = chunks.as_chunks::<4>();
    let mut dot_lanes = [0.0_f64; 4];
    let mut norm_lanes = [0.0_f64; 4];
    for (qq, bq) in q_quads.iter().zip(b_quads.iter()) {
        for lane in 0..4 {
            let qf = f64::from(qq[lane]);
            let vf = f64::from(f32::from_le_bytes(bq[lane]));
            dot_lanes[lane] += qf * vf;
            norm_lanes[lane] += vf * vf;
        }
    }
    let mut dot = (dot_lanes[0] + dot_lanes[1]) + (dot_lanes[2] + dot_lanes[3]);
    let mut norm_b_sq = (norm_lanes[0] + norm_lanes[1]) + (norm_lanes[2] + norm_lanes[3]);
    for (&q, &chunk) in q_rem.iter().zip(b_rem.iter()) {
        let qf = f64::from(q);
        let vf = f64::from(f32::from_le_bytes(chunk));
        dot += qf * vf;
        norm_b_sq += vf * vf;
    }
    if !norm_b_sq.is_finite() {
        return None;
    }
    let denom = query_norm * norm_b_sq.sqrt();
    if !dot.is_finite() || !denom.is_finite() || denom <= f64::from(f32::EPSILON) {
        return Some(0.0);
    }
    #[allow(clippy::cast_possible_truncation)]
    let sim = (dot / denom).clamp(-1.0, 1.0) as f32;
    Some(if sim.is_finite() { sim } else { 0.0 })
}

/// Computes cosine similarity in `[-1.0, 1.0]` between two equal-length finite vectors.
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (a_chunks, a_rem) = a.as_chunks::<4>();
    let (b_chunks, b_rem) = b.as_chunks::<4>();
    let mut dot_lanes = [0.0_f64; 4];
    let mut left_norm_lanes = [0.0_f64; 4];
    let mut right_norm_lanes = [0.0_f64; 4];
    for (ac, bc) in a_chunks.iter().zip(b_chunks.iter()) {
        for lane in 0..4 {
            let xf = f64::from(ac[lane]);
            let yf = f64::from(bc[lane]);
            dot_lanes[lane] += xf * yf;
            left_norm_lanes[lane] += xf * xf;
            right_norm_lanes[lane] += yf * yf;
        }
    }
    let mut dot = (dot_lanes[0] + dot_lanes[1]) + (dot_lanes[2] + dot_lanes[3]);
    let mut norm_a =
        (left_norm_lanes[0] + left_norm_lanes[1]) + (left_norm_lanes[2] + left_norm_lanes[3]);
    let mut norm_b =
        (right_norm_lanes[0] + right_norm_lanes[1]) + (right_norm_lanes[2] + right_norm_lanes[3]);
    for (&x, &y) in a_rem.iter().zip(b_rem.iter()) {
        let xf = f64::from(x);
        let yf = f64::from(y);
        dot += xf * yf;
        norm_a += xf * xf;
        norm_b += yf * yf;
    }
    let denom = norm_a.sqrt() * norm_b.sqrt();
    if !dot.is_finite() || !denom.is_finite() || denom <= f64::from(f32::EPSILON) {
        return 0.0;
    }
    #[allow(clippy::cast_possible_truncation)]
    let sim = (dot / denom).clamp(-1.0, 1.0) as f32;
    if sim.is_finite() { sim } else { 0.0 }
}

/// Partially selects the top `k` highest-scoring `(id, score)` entries in `O(N + K log K)` time.
pub(super) fn select_top_k(scored: &mut Vec<(String, f32)>, k: usize) {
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

    /// Active pictures with no vector from `model`, newest first, each with the
    /// `updated_at` its vector answers. A picture's file does not change, so an edited
    /// title is no reason to look again.
    pub async fn pictures_awaiting_embedding(
        &self,
        model: &str,
        limit: u32,
    ) -> Result<Vec<(String, i64)>, DbError> {
        let stmt = Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT i.id, i.updated_at
             FROM items i
             LEFT JOIN item_embeddings e
               ON e.item_id = i.id AND e.kind = 'image' AND e.model = ?1
             WHERE i.archived = 0 AND i.kind = 'Image' AND i.local_asset_path IS NOT NULL
               AND e.item_id IS NULL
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
        self.cards_in_order(&ids).await
    }

    /// The active cards among `ids`, in that order.
    pub async fn cards_in_order(&self, ids: &[String]) -> Result<Vec<LibraryCard>, DbError> {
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
        Ok(ids.iter().filter_map(|id| by_id.remove(id)).collect())
    }

    /// Every picture's vector from `model`.
    pub async fn picture_vectors(&self, model: &str) -> Result<Vec<(String, Vec<f32>)>, DbError> {
        let rows = embedding::Entity::find()
            .filter(embedding::Column::Kind.eq("image"))
            .filter(embedding::Column::Model.eq(model))
            .all(self.conn())
            .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let dimension = usize::try_from(row.dimension).ok()?;
                let vector = decode_vector_checked(&row.vector, row.dimension, dimension)?;
                Some((row.item_id, vector))
            })
            .collect())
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
        self.cards_in_order(&ids).await
    }
}
