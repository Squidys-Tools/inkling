//! Semantic embedding, vector similarity, typo-tolerant lexical scoring, and
//! Reciprocal Rank Fusion (RRF) for hybrid search.

mod nomic;
mod vision;

pub use nomic::{NomicEmbedder, TEXT_DIMENSION, TEXT_MODEL, onnx_environment};
pub use vision::{ImageEmbedder, NomicVision, PICTURE_EDGE, PICTURE_MODEL};

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use thiserror::Error;

/// What [`Embedder::prepare`] returns.
pub type PrepareFuture<'a> = Pin<Box<dyn Future<Output = Result<(), AiError>> + Send + 'a>>;

/// Standard Reciprocal Rank Fusion constant (`k = 60`).
pub const RRF_K: f32 = 60.0;

#[derive(Debug, Error)]
pub enum AiError {
    #[error("embedding model unavailable: {0}")]
    ModelUnavailable(String),
    #[error("embedding model download failed: {0}")]
    Download(String),
    #[error("embedding failed: {0}")]
    Inference(String),
    #[error("invalid embedding dimensions: expected {expected}, got {actual}")]
    DimensionMismatch { expected: usize, actual: usize },
}

/// A text embedding backend. The app runs [`NomicEmbedder`].
pub trait Embedder: Send + Sync {
    /// Stored with every vector; vectors are compared only within one model.
    fn model_id(&self) -> &str;

    /// Dimensionality of vectors produced by this embedder.
    fn dimensions(&self) -> usize;

    /// Embed a document into an L2-normalized dense vector. Blocks while it computes.
    ///
    /// # Errors
    /// Returns [`AiError`] if the model is not here or fails.
    fn embed(&self, text: &str) -> Result<Vec<f32>, AiError>;

    /// The picture model whose vectors this model's queries can be compared with.
    fn picture_model(&self) -> Option<&str> {
        None
    }

    /// Embed a search query. Blocks while it computes.
    ///
    /// # Errors
    /// Returns [`AiError`] if the model is not here or fails.
    fn embed_query(&self, text: &str) -> Result<Vec<f32>, AiError> {
        self.embed(text)
    }

    /// The lowest cosine similarity to a query that counts as a match.
    fn similarity_floor(&self) -> f32 {
        0.0
    }

    /// Whether the model's files are on this computer.
    fn is_ready(&self) -> bool {
        true
    }

    /// Fetches what the model still needs. This is the only call that uses the network.
    fn prepare(&self) -> PrepareFuture<'_> {
        Box::pin(async { Ok(()) })
    }

    /// Gives back the memory that embedding documents holds, once there are none left.
    fn release(&self) {}
}

/// Hashed bag-of-trigrams stand-in for tests. It matches spelling, not meaning,
/// so it is compiled only for tests and can never ship as the app's embedder.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Clone)]
pub struct HashingEmbedder {
    dim: usize,
}

#[cfg(any(test, feature = "test-support"))]
impl Default for HashingEmbedder {
    fn default() -> Self {
        Self { dim: 384 }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl HashingEmbedder {
    #[must_use]
    pub fn new(dim: usize) -> Self {
        Self { dim: dim.max(8) }
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Embedder for HashingEmbedder {
    fn model_id(&self) -> &'static str {
        "hashing-test"
    }

    fn dimensions(&self) -> usize {
        self.dim
    }

    fn embed(&self, text: &str) -> Result<Vec<f32>, AiError> {
        let mut vec = vec![0.0_f32; self.dim];
        let dim_u64 = u64::try_from(self.dim).unwrap_or(1);

        if text.is_ascii() {
            // Fast path: hash ASCII tokens and trigrams with on-the-fly lowercasing (zero String alloc).
            for token in text
                .as_bytes()
                .split(|b| !b.is_ascii_alphanumeric())
                .filter(|t| !t.is_empty())
            {
                let h = fnv1a_64_ascii_lower(token);
                let idx = usize::try_from(h % dim_u64).unwrap_or(0);
                let sign = if (h >> 63) == 0 { 1.0_f32 } else { -1.0_f32 };
                vec[idx] += sign;

                if token.len() >= 3 {
                    for tri in token.windows(3) {
                        let th = fnv1a_64_ascii_lower(tri);
                        let tidx = usize::try_from(th % dim_u64).unwrap_or(0);
                        let tsign = if (th >> 63) == 0 { 0.5_f32 } else { -0.5_f32 };
                        vec[tidx] += tsign;
                    }
                }
            }
        } else {
            let lower = text.to_lowercase();
            for token in lower
                .split(|c: char| !c.is_alphanumeric())
                .filter(|t| !t.is_empty())
            {
                let bytes = token.as_bytes();
                let h = fnv1a_64(bytes);
                let idx = usize::try_from(h % dim_u64).unwrap_or(0);
                let sign = if (h >> 63) == 0 { 1.0_f32 } else { -1.0_f32 };
                vec[idx] += sign;

                // Character trigrams give partial typo/stem resilience.
                if bytes.len() >= 3 {
                    for tri in bytes.windows(3) {
                        let th = fnv1a_64(tri);
                        let tidx = usize::try_from(th % dim_u64).unwrap_or(0);
                        let tsign = if (th >> 63) == 0 { 0.5_f32 } else { -0.5_f32 };
                        vec[tidx] += tsign;
                    }
                }
            }
        }
        l2_normalize_in_place(&mut vec);
        Ok(vec)
    }
}

#[cfg(any(test, feature = "test-support"))]
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

#[cfg(any(test, feature = "test-support"))]
fn fnv1a_64_ascii_lower(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b.to_ascii_lowercase());
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Normalizes a vector in-place to unit L2 norm.
///
/// Zero vectors remain zero. Any vector containing `NaN` or infinite values is
/// zeroed out rather than propagating non-finite floats.
pub fn l2_normalize_in_place(vec: &mut [f32]) {
    if vec.is_empty() {
        return;
    }
    let (chunks, rem) = vec.as_chunks::<4>();
    let mut lanes = [0.0_f64; 4];
    for chunk in chunks {
        let v0 = f64::from(chunk[0]);
        let v1 = f64::from(chunk[1]);
        let v2 = f64::from(chunk[2]);
        let v3 = f64::from(chunk[3]);
        lanes[0] += v0 * v0;
        lanes[1] += v1 * v1;
        lanes[2] += v2 * v2;
        lanes[3] += v3 * v3;
    }
    let mut norm_sq = (lanes[0] + lanes[1]) + (lanes[2] + lanes[3]);
    for &v in rem {
        let vf = f64::from(v);
        norm_sq += vf * vf;
    }
    let norm = norm_sq.sqrt();
    if !norm.is_finite() || norm <= f64::from(f32::EPSILON) {
        vec.fill(0.0);
        return;
    }
    let inv_norm = 1.0_f64 / norm;
    for v in vec {
        #[allow(clippy::cast_possible_truncation)]
        {
            *v = (f64::from(*v) * inv_norm) as f32;
        }
    }
}

/// Returns an L2-normalized copy of `vec`, safely zeroing non-finite inputs.
#[must_use]
pub fn l2_normalize(vec: &[f32]) -> Vec<f32> {
    let mut out = vec.to_vec();
    l2_normalize_in_place(&mut out);
    out
}

/// Computes the inner (dot) product of two equal-length vectors using 4-way unrolled
/// `f64` accumulators to expose instruction-level parallelism and SIMD auto-vectorization.
///
/// Returns `Ok(0.0)` for empty or non-finite (`NaN`/`Inf`) inputs.
///
/// # Errors
/// Returns [`AiError::DimensionMismatch`] when lengths differ.
pub fn dot_product(a: &[f32], b: &[f32]) -> Result<f32, AiError> {
    if a.len() != b.len() {
        return Err(AiError::DimensionMismatch {
            expected: a.len(),
            actual: b.len(),
        });
    }
    if a.is_empty() {
        return Ok(0.0);
    }
    let (a_chunks, a_rem) = a.as_chunks::<4>();
    let (b_chunks, b_rem) = b.as_chunks::<4>();
    let mut acc = [0.0_f64; 4];
    for (ac, bc) in a_chunks.iter().zip(b_chunks.iter()) {
        acc[0] += f64::from(ac[0]) * f64::from(bc[0]);
        acc[1] += f64::from(ac[1]) * f64::from(bc[1]);
        acc[2] += f64::from(ac[2]) * f64::from(bc[2]);
        acc[3] += f64::from(ac[3]) * f64::from(bc[3]);
    }
    let mut sum = (acc[0] + acc[1]) + (acc[2] + acc[3]);
    for (&x, &y) in a_rem.iter().zip(b_rem.iter()) {
        sum += f64::from(x) * f64::from(y);
    }
    if !sum.is_finite() {
        return Ok(0.0);
    }
    #[allow(clippy::cast_possible_truncation)]
    let result = sum as f32;
    Ok(if result.is_finite() { result } else { 0.0 })
}

/// Computes cosine similarity between two equal-length vectors using 4-way unrolled
/// `f64` accumulators for SIMD auto-vectorization.
///
/// Returns `Ok(0.0)` for empty, zero, or non-finite (`NaN`/`Inf`) inputs.
///
/// # Errors
/// Returns [`AiError::DimensionMismatch`] when lengths differ.
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> Result<f32, AiError> {
    if a.len() != b.len() {
        return Err(AiError::DimensionMismatch {
            expected: a.len(),
            actual: b.len(),
        });
    }
    if a.is_empty() {
        return Ok(0.0);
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
    let mut na =
        (left_norm_lanes[0] + left_norm_lanes[1]) + (left_norm_lanes[2] + left_norm_lanes[3]);
    let mut nb =
        (right_norm_lanes[0] + right_norm_lanes[1]) + (right_norm_lanes[2] + right_norm_lanes[3]);
    for (&x, &y) in a_rem.iter().zip(b_rem.iter()) {
        let xf = f64::from(x);
        let yf = f64::from(y);
        dot += xf * yf;
        na += xf * xf;
        nb += yf * yf;
    }
    let denom = na.sqrt() * nb.sqrt();
    if !dot.is_finite() || !denom.is_finite() || denom <= f64::from(f32::EPSILON) {
        return Ok(0.0);
    }
    #[allow(clippy::cast_possible_truncation)]
    let sim = (dot / denom).clamp(-1.0, 1.0) as f32;
    Ok(if sim.is_finite() { sim } else { 0.0 })
}

/// Reciprocal Rank Fusion over multiple ranked ID lists (e.g. FTS5 + semantic).
///
/// Each list is `(weight, ordered_ids)` where rank 0 is the strongest hit.
/// Duplicate IDs within a single ranking keep their highest rank, non-finite or
/// non-positive weights are ignored, and tied scores break deterministically by ID.
#[must_use]
pub fn rrf_fuse(rankings: &[(f32, &[String])], limit: usize) -> Vec<(String, f32)> {
    if limit == 0 || rankings.is_empty() {
        return Vec::new();
    }
    let max_list_len = rankings
        .iter()
        .filter(|(w, _)| w.is_finite() && *w > 0.0)
        .map(|(_, list)| list.len())
        .max()
        .unwrap_or(0);
    if max_list_len == 0 {
        return Vec::new();
    }
    let estimated_unique = rankings
        .iter()
        .filter(|(w, _)| w.is_finite() && *w > 0.0)
        .map(|(_, list)| list.len())
        .sum::<usize>()
        .min(max_list_len.saturating_mul(2));

    let mut scores: HashMap<&str, f64> = HashMap::with_capacity(estimated_unique);
    let mut seen: HashSet<&str> = HashSet::with_capacity(max_list_len);
    let k_base = f64::from(RRF_K) + 1.0;

    for &(weight, list) in rankings {
        if !weight.is_finite() || weight <= 0.0 || list.is_empty() {
            continue;
        }
        seen.clear();
        let weight_f64 = f64::from(weight);
        let mut unique_rank = 0_usize;
        for id in list {
            let key = id.as_str();
            if !seen.insert(key) {
                continue;
            }
            #[allow(clippy::cast_precision_loss)]
            let contribution = weight_f64 / (k_base + (unique_rank as f64));
            *scores.entry(key).or_insert(0.0) += contribution;
            unique_rank += 1;
        }
    }

    let mut merged: Vec<(&str, f64)> = scores.into_iter().collect();
    let cmp = |a: &(&str, f64), b: &(&str, f64)| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0));
    if merged.len() > limit {
        merged.select_nth_unstable_by(limit, cmp);
        merged.truncate(limit);
    }
    merged.sort_unstable_by(cmp);

    let mut out = Vec::with_capacity(merged.len());
    for (id, score) in merged {
        #[allow(clippy::cast_possible_truncation)]
        out.push((id.to_owned(), score as f32));
    }
    out
}

const STACK_DP_MAX_LEN: usize = 64;
const STACK_DP_BUF_LEN: usize = 3 * (STACK_DP_MAX_LEN + 1);

fn damerau_levenshtein_slice<'a, T: PartialEq>(mut a: &'a [T], mut b: &'a [T]) -> usize {
    // Strip identical prefix and suffix to shrink the DP grid.
    let prefix = a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count();
    a = &a[prefix..];
    b = &b[prefix..];
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    a = &a[..a.len() - suffix];
    b = &b[..b.len() - suffix];

    // Symmetry: keep `b` as the shorter slice to minimize row stride.
    if a.len() < b.len() {
        std::mem::swap(&mut a, &mut b);
    }
    let m = a.len();
    let n = b.len();
    if n == 0 {
        return m;
    }

    let stride = n + 1;
    let mut stack_buf = [0_usize; STACK_DP_BUF_LEN];
    let mut heap_buf = Vec::new();
    let buf: &mut [usize] = if n <= STACK_DP_MAX_LEN {
        &mut stack_buf[..3 * stride]
    } else {
        heap_buf.resize(3 * stride, 0);
        &mut heap_buf
    };

    let mut prev_prev_off = 0;
    let mut prev_off = stride;
    let mut curr_off = 2 * stride;

    for (j, slot) in buf[prev_off..prev_off + stride].iter_mut().enumerate() {
        *slot = j;
    }

    for i in 1..=m {
        buf[curr_off] = i;
        let ai = &a[i - 1];
        let ai_prev = (i > 1).then(|| &a[i - 2]);
        for j in 1..=n {
            let cost = usize::from(ai != &b[j - 1]);
            let del = buf[prev_off + j] + 1;
            let ins = buf[curr_off + j - 1] + 1;
            let sub = buf[prev_off + j - 1] + cost;
            let mut best = del.min(ins).min(sub);
            if let Some(a_prev) = ai_prev
                && j > 1
                && ai == &b[j - 2]
                && a_prev == &b[j - 1]
            {
                best = best.min(buf[prev_prev_off + j - 2] + 1);
            }
            buf[curr_off + j] = best;
        }
        let next_curr = prev_prev_off;
        prev_prev_off = prev_off;
        prev_off = curr_off;
        curr_off = next_curr;
    }
    buf[prev_off + n]
}

/// Optimal-string-alignment Damerau-Levenshtein edit distance over Unicode scalar values.
///
/// Handles empty inputs without allocation and operates on `char` boundaries so
/// multi-byte UTF-8 text (CJK, accented characters, emoji) is measured in characters.
#[must_use]
pub fn damerau_levenshtein(a: &str, b: &str) -> usize {
    if a == b {
        return 0;
    }
    if a.is_ascii() && b.is_ascii() {
        return damerau_levenshtein_slice(a.as_bytes(), b.as_bytes());
    }
    if a.is_empty() {
        return b.chars().count();
    }
    if b.is_empty() {
        return a.chars().count();
    }
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    damerau_levenshtein_slice(&a_chars, &b_chars)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashing_embedder_produces_normalized_semantic_neighbors() {
        let embedder = HashingEmbedder::default();
        let a = embedder.embed("rust async database migration").expect("a");
        let b = embedder.embed("rust async database migrations").expect("b");
        let c = embedder.embed("sourdough banana bread recipe").expect("c");

        assert_eq!(a.len(), 384);
        let related_score = cosine_similarity(&a, &b).expect("related_score");
        let unrelated_score = cosine_similarity(&a, &c).expect("unrelated_score");
        assert!(
            related_score > 0.7,
            "expected high similarity, got {related_score}"
        );
        assert!(
            related_score > unrelated_score,
            "related text should beat unrelated text"
        );
    }

    #[test]
    fn rrf_fuse_boosts_items_present_in_both_rankings() {
        let fts = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        let sem = vec!["c".to_owned(), "d".to_owned(), "a".to_owned()];
        let fused = rrf_fuse(&[(1.0, &fts), (1.0, &sem)], 3);
        assert_eq!(fused.len(), 3);
        let top_two: Vec<&str> = fused.iter().take(2).map(|(id, _)| id.as_str()).collect();
        assert!(top_two.contains(&"a"));
        assert!(top_two.contains(&"c"));
    }

    #[test]
    fn damerau_levenshtein_handles_transpositions() {
        assert_eq!(damerau_levenshtein("inkling", "iknling"), 1);
        assert_eq!(damerau_levenshtein("rust", "rust"), 0);
        assert_eq!(damerau_levenshtein("book", "books"), 1);
    }

    #[test]
    fn l2_normalize_and_cosine_similarity_guard_nan_inf_and_overflow() {
        assert_eq!(l2_normalize(&[f32::NAN, 1.0]), vec![0.0, 0.0]);
        assert_eq!(l2_normalize(&[f32::INFINITY, 1.0]), vec![0.0, 0.0]);
        assert_eq!(l2_normalize(&[f32::NEG_INFINITY, 0.0]), vec![0.0, 0.0]);

        // Large finite values must not overflow norm_sq into NaN.
        let large = l2_normalize(&[3.0e25_f32, 4.0e25_f32]);
        assert!(large.iter().all(|v| v.is_finite()));
        assert!((large[0] - 0.6).abs() < 1e-5);
        assert!((large[1] - 0.8).abs() < 1e-5);

        assert_eq!(
            cosine_similarity(&[f32::NAN, 1.0], &[1.0, 0.0]).expect("nan"),
            0.0
        );
        assert_eq!(
            cosine_similarity(&[1.0, 0.0], &[f32::INFINITY, 0.0]).expect("inf"),
            0.0
        );
        assert_eq!(cosine_similarity(&[], &[]).expect("empty"), 0.0);
        let large_sim = cosine_similarity(&[1.0e25_f32, 0.0], &[1.0e25_f32, 0.0]).expect("large");
        assert!((large_sim - 1.0).abs() < 1e-5);
    }

    #[test]
    fn damerau_levenshtein_handles_empty_and_multibyte_unicode_strings() {
        assert_eq!(damerau_levenshtein("", ""), 0);
        assert_eq!(damerau_levenshtein("", "日本語"), 3);
        assert_eq!(damerau_levenshtein("🦀🔥✨", ""), 3);
        assert_eq!(damerau_levenshtein("café", "cafe"), 1);
        assert_eq!(damerau_levenshtein("日本語", "日本"), 1);
        assert_eq!(damerau_levenshtein("🦀🔥", "🔥🦀"), 1);
        assert_eq!(damerau_levenshtein("naïve", "naïve"), 0);
    }

    #[test]
    fn rrf_fuse_breaks_ties_deterministically_by_id_and_ignores_invalid_weights() {
        let r1 = vec!["z".to_owned(), "a".to_owned(), "m".to_owned()];
        let r2 = vec!["m".to_owned(), "a".to_owned(), "z".to_owned()];
        // z and m both appear at rank 0 and rank 2 => exact tie; "m" must precede "z".
        let fused = rrf_fuse(
            &[
                (1.0, &r1),
                (1.0, &r2),
                (f32::NAN, &r1),
                (f32::INFINITY, &r2),
                (-2.0, &r1),
            ],
            10,
        );
        let ids: Vec<&str> = fused.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, vec!["m", "z", "a"]);

        // Duplicate entries inside a single list are not double-counted.
        let dup = vec!["dup".to_owned(), "dup".to_owned(), "other".to_owned()];
        let single = vec!["other".to_owned(), "dup".to_owned()];
        let fused_dup = rrf_fuse(&[(1.0, &dup), (1.0, &single)], 5);
        assert_eq!(fused_dup[0].0, "dup");
        assert_eq!(fused_dup[1].0, "other");
        assert!((fused_dup[0].1 - fused_dup[1].1).abs() < 1e-6);

        assert_eq!(rrf_fuse(&[(1.0, &r1)], 0).len(), 0);
    }

    #[test]
    fn unrolled_cosine_similarity_and_dot_product_handle_chunks_remainders_and_guards() {
        let a = [1.0_f32, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
        let b = [7.0_f32, 6.0, 5.0, 4.0, 3.0, 2.0, 1.0];
        // dot = 7 + 12 + 15 + 16 + 15 + 12 + 7 = 84
        assert!((dot_product(&a, &b).expect("dot") - 84.0).abs() < 1e-5);
        // norm_sq = 1 + 4 + 9 + 16 + 25 + 36 + 49 = 140 => sim = 84/140 = 0.6
        assert!((cosine_similarity(&a, &b).expect("cos") - 0.6).abs() < 1e-5);

        // Non-finite values in remainder lane are still rejected.
        let mut with_nan = a;
        with_nan[6] = f32::NAN;
        assert_eq!(dot_product(&with_nan, &b).expect("nan dot"), 0.0);
        assert_eq!(cosine_similarity(&with_nan, &b).expect("nan cos"), 0.0);

        // Dimension mismatch returns typed error.
        assert!(matches!(
            dot_product(&a[..3], &b[..4]),
            Err(AiError::DimensionMismatch {
                expected: 3,
                actual: 4
            })
        ));
    }

    #[test]
    fn l2_normalize_in_place_handles_chunks_remainders_and_non_finite_tail() {
        let mut empty: [f32; 0] = [];
        l2_normalize_in_place(&mut empty);

        let mut data = [3.0_f32, 0.0, 0.0, 0.0, 4.0];
        l2_normalize_in_place(&mut data);
        assert!((data[0] - 0.6).abs() < 1e-6);
        assert!((data[4] - 0.8).abs() < 1e-6);

        let mut bad_tail = [1.0_f32, 2.0, 3.0, 4.0, f32::INFINITY];
        l2_normalize_in_place(&mut bad_tail);
        assert_eq!(bad_tail, [0.0; 5]);
    }

    #[test]
    fn rrf_fuse_partial_selection_returns_exact_top_k_with_deterministic_ties() {
        let r1: Vec<String> = (0..25).map(|i| format!("id_{i:02}")).collect();
        let r2: Vec<String> = (0..25).rev().map(|i| format!("id_{i:02}")).collect();
        // Top items at ends (id_00 and id_24) have identical summed RRF scores; id_00 < id_24.
        let top4 = rrf_fuse(&[(1.0, &r1), (1.0, &r2)], 4);
        assert_eq!(top4.len(), 4);
        assert_eq!(top4[0].0, "id_00");
        assert_eq!(top4[1].0, "id_24");
        assert_eq!(top4[2].0, "id_01");
        assert_eq!(top4[3].0, "id_23");
    }

    #[test]
    fn damerau_levenshtein_flat_buffer_handles_long_strings_prefixes_and_symmetry() {
        let long_a = format!("{}ab{}", "x".repeat(80), "y".repeat(40));
        let long_b = format!("{}ba{}", "x".repeat(80), "y".repeat(40));
        assert_eq!(damerau_levenshtein(&long_a, &long_b), 1);
        assert_eq!(damerau_levenshtein(&long_b, &long_a), 1);

        // Long strings exceeding STACK_DP_MAX_LEN without common prefix/suffix hit heap flat buffer.
        let distinct_a: String = (0_u8..90).map(|i| char::from(b'a' + (i % 26))).collect();
        let mut distinct_b = distinct_a.clone();
        distinct_b.replace_range(40..42, "zz");
        assert_eq!(damerau_levenshtein(&distinct_a, &distinct_b), 2);
        assert_eq!(damerau_levenshtein(&distinct_b, &distinct_a), 2);
    }

    #[test]
    fn ascii_fast_paths_preserve_exact_embedder_and_edit_distance_parity() {
        let embedder = HashingEmbedder::default();
        let mixed = embedder
            .embed("Rust Async-IO, SQLite3 & FTS5!")
            .expect("mixed");
        let lower = embedder
            .embed("rust async-io, sqlite3 & fts5!")
            .expect("lower");
        assert_eq!(mixed, lower);

        // Unicode path still works cleanly.
        let unicode = embedder.embed("Café 日本語 Rust").expect("unicode");
        assert_eq!(unicode.len(), 384);
        assert!(unicode.iter().any(|&v| v != 0.0));

        // ASCII damerau_levenshtein matches expected distances including transpositions.
        assert_eq!(damerau_levenshtein("algorithm", "algrithm"), 1);
        assert_eq!(damerau_levenshtein("ca", "abc"), 3);
    }
}
