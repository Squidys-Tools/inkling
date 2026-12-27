use std::collections::HashSet;

/// Merges fresh semantic/full search hits onto already-visible instant matches
/// without shifting the visual position of any card already on screen
/// (100% parity with Inkling's `searchQuery.ts` stability invariant).
#[must_use]
pub fn merge_stable_search_ids<S: std::hash::BuildHasher>(
    shown_ids: &[String],
    fresh_ids: &[String],
    removed_ids: &HashSet<String, S>,
) -> Vec<String> {
    let mut out = Vec::with_capacity(shown_ids.len() + fresh_ids.len());
    let mut seen = HashSet::with_capacity(shown_ids.len() + fresh_ids.len());

    for id in shown_ids {
        if !removed_ids.contains(id) && seen.insert(id.as_str()) {
            out.push(id.clone());
        }
    }
    for id in fresh_ids {
        if !removed_ids.contains(id) && seen.insert(id.as_str()) {
            out.push(id.clone());
        }
    }
    out
}
