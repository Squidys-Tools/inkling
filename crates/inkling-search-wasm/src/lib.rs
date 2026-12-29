//! Client-side fuzzy, typo-tolerant, and BM25-ranked full-text search engine for
//! Inkling's embedded browser demo, compiled to WebAssembly (`wasm32-unknown-unknown`).

#![allow(clippy::cast_precision_loss)]
mod ffi;

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

const BM25_K1: f64 = 1.2;
const BM25_B: f64 = 0.75;

#[must_use]
const fn fold_char(ch: char) -> char {
    match ch {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        other => other,
    }
}

/// Lowercases and folds common diacritics for search matching.
#[must_use]
pub fn fold_text(input: &str) -> String {
    if input.is_ascii() {
        return input.to_ascii_lowercase();
    }
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_ascii() {
            out.push(ch.to_ascii_lowercase());
        } else {
            for lower in ch.to_lowercase() {
                out.push(fold_char(lower));
            }
        }
    }
    out
}

fn extract_letter_terms(text: &str) -> Vec<String> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut start: Option<usize> = None;
    for (idx, ch) in text.char_indices() {
        if ch.is_alphabetic() {
            if start.is_none() {
                start = Some(idx);
            }
        } else if let Some(s) = start.take() {
            seen.insert(&text[s..idx]);
        }
    }
    if let Some(s) = start {
        seen.insert(&text[s..]);
    }
    seen.into_iter().map(str::to_owned).collect()
}

fn count_term_freqs(text: &str) -> (HashMap<String, u32>, u32) {
    let mut freqs: HashMap<String, u32> = HashMap::new();
    let mut total = 0_u32;
    let mut start: Option<usize> = None;
    for (idx, ch) in text.char_indices() {
        if ch.is_alphanumeric() {
            if start.is_none() {
                start = Some(idx);
            }
        } else if let Some(s) = start.take() {
            let tok = &text[s..idx];
            if let Some(count) = freqs.get_mut(tok) {
                *count += 1;
            } else {
                freqs.insert(tok.to_owned(), 1);
            }
            total += 1;
        }
    }
    if let Some(s) = start {
        let tok = &text[s..];
        if let Some(count) = freqs.get_mut(tok) {
            *count += 1;
        } else {
            freqs.insert(tok.to_owned(), 1);
        }
        total += 1;
    }
    (freqs, total)
}

const MAX_STACK_EDIT_COLS: usize = 64;

/// Damerau-Levenshtein edit distance (adjacent transpositions count as 1 edit),
/// returning `max_dist + 1` early whenever no path can stay within `max_dist`.
#[must_use]
pub fn damerau_levenshtein_bounded(a: &[char], b: &[char], max_dist: usize) -> usize {
    let a_len = a.len();
    let b_len = b.len();
    if a_len.abs_diff(b_len) > max_dist {
        return max_dist + 1;
    }
    if a_len == 0 {
        return b_len;
    }
    if b_len == 0 {
        return a_len;
    }

    let width = b_len + 1;
    if width <= MAX_STACK_EDIT_COLS {
        let mut before = [0_usize; MAX_STACK_EDIT_COLS];
        let mut prev = [0_usize; MAX_STACK_EDIT_COLS];
        let mut curr = [0_usize; MAX_STACK_EDIT_COLS];
        for (j, slot) in prev.iter_mut().take(width).enumerate() {
            *slot = j;
        }
        return damerau_levenshtein_rows(
            a,
            b,
            max_dist,
            &mut before[..width],
            &mut prev[..width],
            &mut curr[..width],
        );
    }

    let mut before = vec![0_usize; width];
    let mut prev: Vec<usize> = (0..width).collect();
    let mut curr = vec![0_usize; width];
    damerau_levenshtein_rows(a, b, max_dist, &mut before, &mut prev, &mut curr)
}

fn damerau_levenshtein_rows<'a>(
    a: &[char],
    b: &[char],
    max_dist: usize,
    mut before: &'a mut [usize],
    mut prev: &'a mut [usize],
    mut curr: &'a mut [usize],
) -> usize {
    let a_len = a.len();
    let b_len = b.len();
    for i in 1..=a_len {
        curr[0] = i;
        let mut row_best = i;
        let a_cur = a[i - 1];
        let a_prev = if i > 1 { Some(a[i - 2]) } else { None };
        for j in 1..=b_len {
            let b_cur = b[j - 1];
            let cost = usize::from(a_cur != b_cur);
            let mut val = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a_prev == Some(b_cur) && a_cur == b[j - 2] {
                val = val.min(before[j - 2] + 1);
            }
            curr[j] = val;
            if val < row_best {
                row_best = val;
            }
        }
        if row_best > max_dist {
            return max_dist + 1;
        }
        std::mem::swap(&mut before, &mut prev);
        std::mem::swap(&mut prev, &mut curr);
    }

    if prev[b_len] <= max_dist {
        prev[b_len]
    } else {
        max_dist + 1
    }
}

/// Returns up to `limit` indexed vocabulary terms closest to `word` (same 2-letter prefix,
/// edit distance <= 1 for 4..7 chars or <= 2 for >= 8 chars, ranked by doc frequency).
#[must_use]
pub fn nearest_terms<S: std::hash::BuildHasher>(
    word: &str,
    vocab: &HashMap<String, u32, S>,
    limit: usize,
) -> Vec<String> {
    let folded = fold_text(word.trim());
    let word_chars: Vec<char> = folded.chars().collect();
    if word_chars.len() < 4 || !word_chars.iter().all(|c| c.is_alphabetic()) {
        return Vec::new();
    }
    let max_dist = if word_chars.len() < 8 { 1 } else { 2 };
    let p0 = word_chars[0];
    let p1 = word_chars[1];

    let mut best_dist = max_dist;
    let mut found: Vec<(&str, u32)> = Vec::new();
    let mut cand_chars: Vec<char> = Vec::with_capacity(32);

    for (term, &docs) in vocab {
        if term == &folded {
            continue;
        }
        let mut chars = term.chars();
        if chars.next() != Some(p0) || chars.next() != Some(p1) {
            continue;
        }
        cand_chars.clear();
        cand_chars.push(p0);
        cand_chars.push(p1);
        cand_chars.extend(chars);
        let dist = damerau_levenshtein_bounded(&word_chars, &cand_chars, best_dist);
        if dist > best_dist {
            continue;
        }
        if dist < best_dist {
            best_dist = dist;
            found.clear();
        }
        found.push((term.as_str(), docs));
    }

    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    found
        .into_iter()
        .take(limit)
        .map(|(term, _)| term.to_owned())
        .collect()
}

#[derive(Debug, Clone)]
struct IndexedDoc {
    slot: u32,
    recency_rank: u32,
    title_folded: String,
    text_folded: String,
    term_freqs: HashMap<String, u32>,
    doc_len: u32,
    letter_terms: Vec<String>,
}

/// In-memory client-side search index for `/demo/` with exact multi-word matching,
/// Damerau-Levenshtein typo recovery, title-phrase boost, and BM25 relevance ranking.
#[derive(Debug, Default)]
pub struct DemoSearchIndex {
    docs: HashMap<u32, IndexedDoc>,
    doc_freq: HashMap<String, u32>,
    letter_vocab: HashMap<String, u32>,
    total_tokens: u64,
}

impl DemoSearchIndex {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.docs.clear();
        self.doc_freq.clear();
        self.letter_vocab.clear();
        self.total_tokens = 0;
    }

    pub fn remove(&mut self, slot: u32) {
        if let Some(old) = self.docs.remove(&slot) {
            self.total_tokens = self.total_tokens.saturating_sub(u64::from(old.doc_len));
            for term in old.term_freqs.keys() {
                if let Some(count) = self.doc_freq.get_mut(term) {
                    *count = count.saturating_sub(1);
                    if *count == 0 {
                        self.doc_freq.remove(term);
                    }
                }
            }
            for term in &old.letter_terms {
                if let Some(count) = self.letter_vocab.get_mut(term) {
                    *count = count.saturating_sub(1);
                    if *count == 0 {
                        self.letter_vocab.remove(term);
                    }
                }
            }
        }
    }

    /// Inserts or replaces a document at `slot` with an explicit `recency_rank`
    /// (`0` = most recent, higher = older) used as a stable tie-breaker.
    pub fn upsert(&mut self, slot: u32, recency_rank: u32, title: &str, text: &str) {
        self.remove(slot);
        let title_folded = fold_text(title);
        let body_folded = fold_text(text);
        let text_folded = if title_folded.is_empty() {
            body_folded
        } else if body_folded.is_empty() {
            title_folded.clone()
        } else {
            format!("{title_folded} {body_folded}")
        };
        let (term_freqs, doc_len) = count_term_freqs(&text_folded);
        let letter_terms = extract_letter_terms(&text_folded);

        for term in term_freqs.keys() {
            if let Some(count) = self.doc_freq.get_mut(term.as_str()) {
                *count += 1;
            } else {
                self.doc_freq.insert(term.clone(), 1);
            }
        }
        for term in &letter_terms {
            if let Some(count) = self.letter_vocab.get_mut(term.as_str()) {
                *count += 1;
            } else {
                self.letter_vocab.insert(term.clone(), 1);
            }
        }
        self.total_tokens += u64::from(doc_len);

        self.docs.insert(
            slot,
            IndexedDoc {
                slot,
                recency_rank,
                title_folded,
                text_folded,
                term_freqs,
                doc_len,
                letter_terms,
            },
        );
    }

    /// Searches indexed documents and returns up to `limit` matching `slot` IDs ordered by:
    /// 1. Title contains the full query phrase (exact product contract)
    /// 2. Higher BM25 score across matched terms
    /// 3. Recency rank (most recent first)
    #[must_use]
    pub fn search(&self, query: &str, limit: usize) -> Vec<u32> {
        if limit == 0 || self.docs.is_empty() {
            return Vec::new();
        }
        let folded_query = fold_text(query);
        let words: Vec<&str> = folded_query.split_whitespace().collect();
        if words.is_empty() {
            let mut all: Vec<&IndexedDoc> = self.docs.values().collect();
            all.sort_unstable_by_key(|d| (d.recency_rank, d.slot));
            return all.into_iter().take(limit).map(|d| d.slot).collect();
        }

        let matched_exact: Vec<&IndexedDoc> = self
            .docs
            .values()
            .filter(|doc| words.iter().all(|w| doc.text_folded.contains(w)))
            .collect();

        let phrase = words.join(" ");
        let doc_count = self.docs.len() as f64;
        let avg_dl = ((self.total_tokens as f64) / doc_count).max(1.0);

        let mut scored: Vec<(bool, f64, u32, u32)> = if !matched_exact.is_empty() {
            let idfs: Vec<f64> = words
                .iter()
                .map(|w| {
                    let df = f64::from(*self.doc_freq.get(*w).unwrap_or(&1));
                    ((doc_count - df + 0.5) / (df + 0.5)).ln_1p()
                })
                .collect();
            matched_exact
                .into_iter()
                .map(|doc| {
                    let title_match = !phrase.is_empty() && doc.title_folded.contains(&phrase);
                    let bm25 = Self::score_bm25_exact(doc, &words, &idfs, avg_dl);
                    (title_match, bm25, doc.recency_rank, doc.slot)
                })
                .collect()
        } else if let Some(corrected) = self.correct_typos(&words) {
            let matched = self.filter_docs(&corrected);
            matched
                .into_iter()
                .map(|doc| {
                    let title_match = !phrase.is_empty() && doc.title_folded.contains(&phrase);
                    let bm25 = self.score_bm25(doc, &corrected, doc_count, avg_dl);
                    (title_match, bm25, doc.recency_rank, doc.slot)
                })
                .collect()
        } else {
            return Vec::new();
        };

        scored.sort_unstable_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| a.3.cmp(&b.3))
        });

        scored
            .into_iter()
            .take(limit)
            .map(|entry| entry.3)
            .collect()
    }

    fn filter_docs<'a>(&'a self, word_groups: &[Vec<String>]) -> Vec<&'a IndexedDoc> {
        self.docs
            .values()
            .filter(|doc| {
                word_groups
                    .iter()
                    .all(|choices| choices.iter().any(|w| doc.text_folded.contains(w.as_str())))
            })
            .collect()
    }

    fn correct_typos(&self, words: &[&str]) -> Option<Vec<Vec<String>>> {
        let mut any_corrected = false;
        let mut out = Vec::with_capacity(words.len());
        for &word in words {
            let exists = self.docs.values().any(|doc| doc.text_folded.contains(word));
            if exists {
                out.push(vec![word.to_owned()]);
            } else {
                let suggestions = nearest_terms(word, &self.letter_vocab, 3);
                if suggestions.is_empty() {
                    out.push(vec![word.to_owned()]);
                } else {
                    any_corrected = true;
                    out.push(suggestions);
                }
            }
        }
        any_corrected.then_some(out)
    }

    fn score_bm25_exact(doc: &IndexedDoc, words: &[&str], idfs: &[f64], avg_dl: f64) -> f64 {
        let dl = f64::from(doc.doc_len);
        let norm = BM25_K1 * BM25_B.mul_add(dl / avg_dl, 1.0 - BM25_B);
        let mut score = 0.0_f64;

        for (&term, &idf) in words.iter().zip(idfs.iter()) {
            let tf = f64::from(*doc.term_freqs.get(term).unwrap_or(&0));
            if tf > 0.0 {
                score += idf * ((tf * (BM25_K1 + 1.0)) / (tf + norm));
            } else if doc.text_folded.contains(term) {
                score += 0.25;
            }
        }
        score
    }

    fn score_bm25(
        &self,
        doc: &IndexedDoc,
        word_groups: &[Vec<String>],
        doc_count: f64,
        avg_dl: f64,
    ) -> f64 {
        let dl = f64::from(doc.doc_len);
        let norm = BM25_K1 * (1.0 - BM25_B + BM25_B * (dl / avg_dl));
        let mut score = 0.0_f64;

        for choices in word_groups {
            let mut best_group_score = 0.0_f64;
            for term in choices {
                let tf = f64::from(*doc.term_freqs.get(term).unwrap_or(&0));
                if tf > 0.0 {
                    let df = f64::from(*self.doc_freq.get(term).unwrap_or(&1));
                    let idf = ((doc_count - df + 0.5) / (df + 0.5)).ln_1p();
                    let s = idf * ((tf * (BM25_K1 + 1.0)) / (tf + norm));
                    if s > best_group_score {
                        best_group_score = s;
                    }
                } else if doc.text_folded.contains(term.as_str()) {
                    best_group_score = best_group_score.max(0.25);
                }
            }
            score += best_group_score;
        }
        score
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_phrase_title_boost_and_bm25_ranking() {
        let mut index = DemoSearchIndex::new();
        index.upsert(
            1,
            0,
            "Morning coffee notes",
            "morning coffee notes pour over recipe",
        );
        index.upsert(
            2,
            1,
            "Architecture journal",
            "brutalist concrete museum photo coffee",
        );
        index.upsert(
            3,
            2,
            "Coffee",
            "single origin espresso coffee tasting coffee",
        );

        let hits = index.search("coffee", 10);
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0], 3);
        assert_eq!(hits[1], 1);
        assert_eq!(hits[2], 2);
    }

    #[test]
    fn damerau_levenshtein_recovers_transpositions_and_typos() {
        let mut index = DemoSearchIndex::new();
        index.upsert(
            10,
            0,
            "Japanese architecture",
            "japanese timber architecture pavilions",
        );
        index.upsert(11, 1, "Ceramic bowls", "handmade stoneware bowls");

        let hits = index.search("archtiecture", 10);
        assert_eq!(hits, vec![10]);

        let hits2 = index.search("cermic", 10);
        assert_eq!(hits2, vec![11]);
    }

    #[test]
    fn remove_updates_doc_frequencies_cleanly() {
        let mut index = DemoSearchIndex::new();
        index.upsert(1, 0, "Koto", "koto music");
        assert_eq!(index.search("koto", 5), vec![1]);
        index.remove(1);
        assert_eq!(index.search("koto", 5), Vec::<u32>::new());
    }
}
