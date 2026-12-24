//! Typo tolerance for search words, as `packages/ingestion/src/typos.ts` has it.

use regex::Regex;
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

static MARKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{M}").expect("a valid pattern"));
static LETTERS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\p{L}+$").expect("a valid pattern"));

/// A query word folded the way the index folds its words: lowercase, without diacritics.
pub fn fold(word: &str) -> String {
    let apart: String = word.to_lowercase().nfd().collect();
    MARKS.replace_all(&apart, "").into_owned()
}

/// How a word may be misspelled: up to `distance` edits after its first two letters, which bound
/// the index scan.
pub struct Tolerance {
    pub distance: usize,
    pub first: char,
    pub second: char,
    pub length: usize,
}

/// Short words and words with digits or symbols are never corrected.
pub fn tolerance(word: &str) -> Option<Tolerance> {
    let length = word.chars().count();
    if length < 4 || !LETTERS.is_match(word) {
        return None;
    }
    let mut letters = word.chars();
    Some(Tolerance {
        distance: if length < 8 { 1 } else { 2 },
        first: letters.next()?,
        second: letters.next()?,
        length,
    })
}

/// Edit distance with adjacent swaps counted as one edit, or `None` once it is over `most`.
fn edit_distance(left: &str, right: &str, most: usize) -> Option<usize> {
    let (a, b): (Vec<char>, Vec<char>) = (left.chars().collect(), right.chars().collect());
    if a.len().abs_diff(b.len()) > most {
        return None;
    }
    let mut before = vec![0; b.len() + 1];
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut current = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut value = (previous[j] + 1)
                .min(current[j - 1] + 1)
                .min(previous[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                value = value.min(before[j - 2] + 1);
            }
            current[j] = value;
        }
        if current.iter().all(|value| *value > most) {
            return None;
        }
        before = std::mem::replace(&mut previous, current);
    }
    Some(previous[b.len()]).filter(|distance| *distance <= most)
}

/// The indexed words, given with how many items use each, nearest a word the index lacks: only
/// the closest distance found, the most widely used first, at most three, so a typo widens a
/// search without flooding it.
pub fn nearest(word: &str, within: &Tolerance, terms: Vec<(String, i64)>) -> Vec<String> {
    let start = String::from_iter([within.first, within.second]);
    let mut nearest = within.distance;
    let mut found: Vec<(String, i64)> = Vec::new();
    for (term, items) in terms {
        if term == word || !term.starts_with(&start) {
            continue;
        }
        let Some(distance) = edit_distance(word, &term, nearest) else {
            continue;
        };
        if distance < nearest {
            nearest = distance;
            found.clear();
        }
        found.push((term, items));
    }
    found.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    found.into_iter().take(3).map(|(term, _)| term).collect()
}
