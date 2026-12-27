//! Semantic embedding, vector similarity, typo-tolerant lexical scoring, and
//! Reciprocal Rank Fusion (RRF) for hybrid search.

use std::collections::HashMap;
use thiserror::Error;

/// Default embedding dimension matching BGE-small / MiniLM-class local models.
pub const DEFAULT_EMBEDDING_DIM: usize = 384;

/// Standard Reciprocal Rank Fusion constant (`k = 60`).
pub const RRF_K: f32 = 60.0;

#[derive(Debug, Error)]
pub enum AiError {
    #[error("embedding model unavailable: {0}")]
    ModelUnavailable(String),
    #[error("invalid embedding dimensions: expected {expected}, got {actual}")]
    DimensionMismatch { expected: usize, actual: usize },
}

/// Pluggable text embedding backend (e.g. local ONNX Runtime or deterministic test stub).
pub trait Embedder: Send + Sync {
    /// Dimensionality of vectors produced by this embedder.
    fn dimensions(&self) -> usize;

    /// Embed a document or search query into an L2-normalized dense vector.
    ///
    /// # Errors
    /// Returns [`AiError`] if the underlying model fails.
    fn embed(&self, text: &str) -> Result<Vec<f32>, AiError>;

    /// Embed a batch of texts. Implementations may override for batched inference.
    ///
    /// # Errors
    /// Returns [`AiError`] if any item fails to embed.
    fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, AiError> {
        texts.iter().map(|t| self.embed(t)).collect()
    }
}

/// Deterministic, zero-dependency hashed bag-of-trigrams embedder used for
/// offline fallbacks and fast deterministic tests.
#[derive(Debug, Clone)]
pub struct HashingEmbedder {
    dim: usize,
}

impl Default for HashingEmbedder {
    fn default() -> Self {
        Self {
            dim: DEFAULT_EMBEDDING_DIM,
        }
    }
}

impl HashingEmbedder {
    #[must_use]
    pub fn new(dim: usize) -> Self {
        Self { dim: dim.max(8) }
    }
}

impl Embedder for HashingEmbedder {
    fn dimensions(&self) -> usize {
        self.dim
    }

    fn embed(&self, text: &str) -> Result<Vec<f32>, AiError> {
        let mut vec = vec![0.0_f32; self.dim];
        let lower = text.to_lowercase();
        for token in lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| !t.is_empty())
        {
            let h = fnv1a_64(token.as_bytes());
            let idx = usize::try_from(h % u64::try_from(self.dim).unwrap_or(1)).unwrap_or(0);
            let sign = if (h >> 63) == 0 { 1.0_f32 } else { -1.0_f32 };
            vec[idx] += sign;

            // Character trigrams give partial typo/stem resilience.
            let bytes = token.as_bytes();
            if bytes.len() >= 3 {
                for tri in bytes.windows(3) {
                    let th = fnv1a_64(tri);
                    let tidx =
                        usize::try_from(th % u64::try_from(self.dim).unwrap_or(1)).unwrap_or(0);
                    let tsign = if (th >> 63) == 0 { 0.5_f32 } else { -0.5_f32 };
                    vec[tidx] += tsign;
                }
            }
        }
        l2_normalize_in_place(&mut vec);
        Ok(vec)
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Normalizes a vector in-place to unit L2 norm. Zero vectors remain zero.
pub fn l2_normalize_in_place(vec: &mut [f32]) {
    let norm_sq: f32 = vec.iter().map(|v| v * v).sum();
    if norm_sq > f32::EPSILON {
        let inv = norm_sq.sqrt().recip();
        for v in vec {
            *v *= inv;
        }
    }
}

/// Computes cosine similarity between two equal-length vectors.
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
    let mut dot = 0.0_f32;
    let mut na = 0.0_f32;
    let mut nb = 0.0_f32;
    for (&x, &y) in a.iter().zip(b.iter()) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom <= f32::EPSILON {
        return Ok(0.0);
    }
    Ok(dot / denom)
}

/// Reciprocal Rank Fusion over multiple ranked ID lists (e.g. FTS5 + semantic).
///
/// Each list is `(weight, ordered_ids)` where rank 0 is the strongest hit.
#[must_use]
pub fn rrf_fuse(rankings: &[(f32, &[String])], limit: usize) -> Vec<(String, f32)> {
    let mut scores: HashMap<&str, f32> = HashMap::new();
    for &(weight, list) in rankings {
        if weight <= 0.0 {
            continue;
        }
        for (rank, id) in list.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let contribution = weight / (RRF_K + (rank as f32) + 1.0);
            *scores.entry(id.as_str()).or_insert(0.0) += contribution;
        }
    }
    let mut merged: Vec<(String, f32)> = scores
        .into_iter()
        .map(|(id, score)| (id.to_owned(), score))
        .collect();
    merged.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    merged.truncate(limit);
    merged
}

/// Bounded Damerau-Levenshtein edit distance for typo-tolerant search suggestions.
#[must_use]
pub fn damerau_levenshtein(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let m = a_chars.len();
    let n = b_chars.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut dp = vec![vec![0_usize; n + 1]; m + 1];
    for (i, row) in dp.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in dp[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=m {
        for j in 1..=n {
            let cost = usize::from(a_chars[i - 1] != b_chars[j - 1]);
            let del = dp[i - 1][j] + 1;
            let ins = dp[i][j - 1] + 1;
            let sub = dp[i - 1][j - 1] + cost;
            let mut best = del.min(ins).min(sub);
            if i > 1
                && j > 1
                && a_chars[i - 1] == b_chars[j - 2]
                && a_chars[i - 2] == b_chars[j - 1]
            {
                best = best.min(dp[i - 2][j - 2] + 1);
            }
            dp[i][j] = best;
        }
    }
    dp[m][n]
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

        assert_eq!(a.len(), DEFAULT_EMBEDDING_DIM);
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
}
