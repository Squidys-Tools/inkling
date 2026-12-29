use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// A search hit carrying its card identifier and relevance score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoredSearchHit {
    pub id: String,
    pub score: f32,
}

#[inline]
#[must_use]
const fn sanitize_score(score: f32) -> f32 {
    if score.is_finite() {
        score
    } else {
        f32::NEG_INFINITY
    }
}

#[inline]
#[must_use]
pub(crate) fn cmp_scored_hits(left: &ScoredSearchHit, right: &ScoredSearchHit) -> Ordering {
    sanitize_score(right.score)
        .total_cmp(&sanitize_score(left.score))
        .then_with(|| left.id.cmp(&right.id))
}

/// Merges fresh search hits onto already-visible instant matches without shifting on-screen cards.
///
/// Preserves Inkling's `searchQuery.ts` stability invariant while filtering out `removed_ids`.
#[must_use]
pub fn merge_stable_search_ids<S: std::hash::BuildHasher>(
    shown_ids: &[String],
    fresh_ids: &[String],
    removed_ids: &HashSet<String, S>,
) -> Vec<String> {
    let cap = shown_ids.len().saturating_add(fresh_ids.len());
    if cap == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(cap);
    let mut seen = HashSet::with_capacity(cap);

    if removed_ids.is_empty() {
        for id in shown_ids.iter().chain(fresh_ids.iter()) {
            if seen.insert(id.as_str()) {
                out.push(id.clone());
            }
        }
        return out;
    }

    for id in shown_ids.iter().chain(fresh_ids.iter()) {
        if !removed_ids.contains(id) && seen.insert(id.as_str()) {
            out.push(id.clone());
        }
    }
    out
}

/// Deduplicates and merges instant and semantic scored search hits by card ID.
///
/// Retains the higher score per ID with preallocated `HashMap` and output `Vec`
/// capacities to eliminate rehashing and buffer growth.
#[must_use]
pub fn merge_scored_search_hits(
    instant_hits: &[ScoredSearchHit],
    full_hits: &[ScoredSearchHit],
) -> Vec<ScoredSearchHit> {
    let max_hits = instant_hits.len().saturating_add(full_hits.len());
    if max_hits == 0 {
        return Vec::new();
    }
    let mut index_by_id: HashMap<&str, usize> = HashMap::with_capacity(max_hits);
    let mut merged: Vec<ScoredSearchHit> = Vec::with_capacity(max_hits);

    for hit in instant_hits.iter().chain(full_hits.iter()) {
        let score = sanitize_score(hit.score);
        if let Some(&pos) = index_by_id.get(hit.id.as_str()) {
            if score > merged[pos].score {
                merged[pos].score = score;
            }
        } else {
            let pos = merged.len();
            index_by_id.insert(hit.id.as_str(), pos);
            merged.push(ScoredSearchHit {
                id: hit.id.clone(),
                score,
            });
        }
    }

    merged.sort_unstable_by(cmp_scored_hits);
    merged
}

/// Retains and orders the top `limit` hits in `O(N + K log K)` average time using
/// `select_nth_unstable_by` partial selection instead of sorting all `N` elements.
pub fn top_k_search_hits(hits: &mut Vec<ScoredSearchHit>, limit: usize) {
    if limit == 0 {
        hits.clear();
        return;
    }
    if limit < hits.len() {
        hits.select_nth_unstable_by(limit, cmp_scored_hits);
        hits.truncate(limit);
    }
    hits.sort_unstable_by(cmp_scored_hits);
}

#[inline]
#[must_use]
fn cmp_borrowed_hits(left: &(&str, f32), right: &(&str, f32)) -> Ordering {
    right.1.total_cmp(&left.1).then_with(|| left.0.cmp(right.0))
}

/// Deduplicates and merges instant and semantic scored search hits, returning only
/// the top `limit` hits using partial `O(N + K log K)` selection without cloning
/// discarded card IDs.
#[must_use]
pub fn merge_top_k_search_hits(
    instant_hits: &[ScoredSearchHit],
    full_hits: &[ScoredSearchHit],
    limit: usize,
) -> Vec<ScoredSearchHit> {
    if limit == 0 {
        return Vec::new();
    }
    let max_hits = instant_hits.len().saturating_add(full_hits.len());
    if max_hits == 0 {
        return Vec::new();
    }
    let mut index_by_id: HashMap<&str, usize> = HashMap::with_capacity(max_hits);
    let mut merged: Vec<(&str, f32)> = Vec::with_capacity(max_hits);

    for hit in instant_hits.iter().chain(full_hits.iter()) {
        let score = sanitize_score(hit.score);
        let id = hit.id.as_str();
        if let Some(&pos) = index_by_id.get(id) {
            if score > merged[pos].1 {
                merged[pos].1 = score;
            }
        } else {
            let pos = merged.len();
            index_by_id.insert(id, pos);
            merged.push((id, score));
        }
    }

    if limit < merged.len() {
        merged.select_nth_unstable_by(limit, cmp_borrowed_hits);
        merged.truncate(limit);
    }
    merged.sort_unstable_by(cmp_borrowed_hits);

    merged
        .into_iter()
        .map(|(id, score)| ScoredSearchHit {
            id: id.to_owned(),
            score,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_merge_fast_paths_empty_removed_and_empty_inputs() {
        let empty: HashSet<String> = HashSet::new();
        assert_eq!(merge_stable_search_ids(&[], &[], &empty).len(), 0);

        let shown = vec!["a".to_owned(), "b".to_owned()];
        let fresh = vec!["b".to_owned(), "c".to_owned(), "a".to_owned()];
        assert_eq!(
            merge_stable_search_ids(&shown, &fresh, &empty),
            vec!["a", "b", "c"]
        );
    }

    #[test]
    fn top_k_partial_selection_matches_full_sort_across_limits_and_ties() {
        let instant: Vec<ScoredSearchHit> = (0_u16..64)
            .map(|i| ScoredSearchHit {
                id: format!("id-{i:03}"),
                score: f32::from((i * 17) % 23) * 0.1,
            })
            .collect();
        let full: Vec<ScoredSearchHit> = (32_u16..96)
            .map(|i| ScoredSearchHit {
                id: format!("id-{i:03}"),
                score: f32::from((i * 13) % 29) * 0.1,
            })
            .collect();

        let expected_all = merge_scored_search_hits(&instant, &full);
        assert_eq!(merge_top_k_search_hits(&instant, &full, 0).len(), 0);
        for limit in [1, 5, 16, 48, expected_all.len(), expected_all.len() + 10] {
            let actual = merge_top_k_search_hits(&instant, &full, limit);
            let want_len = limit.min(expected_all.len());
            assert_eq!(actual, expected_all[..want_len]);
        }
    }

    #[test]
    fn merge_scored_hits_deduplicates_with_highest_score_and_stable_ties() {
        let instant = vec![
            ScoredSearchHit {
                id: "card-b".to_owned(),
                score: 0.6,
            },
            ScoredSearchHit {
                id: "card-a".to_owned(),
                score: 0.9,
            },
        ];
        let full = vec![
            ScoredSearchHit {
                id: "card-b".to_owned(),
                score: 0.95,
            },
            ScoredSearchHit {
                id: "card-c".to_owned(),
                score: 0.9,
            },
            ScoredSearchHit {
                id: "card-nan".to_owned(),
                score: f32::NAN,
            },
        ];

        let merged = merge_scored_search_hits(&instant, &full);
        let ids: Vec<&str> = merged.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, vec!["card-b", "card-a", "card-c", "card-nan"]);
        assert!((merged[0].score - 0.95).abs() < f32::EPSILON);
    }
}
