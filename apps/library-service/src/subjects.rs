//! Which Smart Spaces collect photos of a subject ("Cats"), as
//! `packages/ingestion/src/photo-subjects.ts` decides it.

use regex::Regex;
use std::sync::LazyLock;

const SUBJECTS: [(&str, &[&str]); 10] = [
    (
        "cat",
        &[
            "cat", "cats", "kitten", "kittens", "kitty", "kitties", "feline", "felines",
        ],
    ),
    (
        "dog",
        &[
            "dog", "dogs", "puppy", "puppies", "doggy", "doggies", "canine", "canines",
        ],
    ),
    ("bird", &["bird", "birds"]),
    ("horse", &["horse", "horses", "pony", "ponies"]),
    ("car", &["car", "cars", "automobile", "automobiles"]),
    ("bicycle", &["bicycle", "bicycles", "bike", "bikes"]),
    ("flower", &["flower", "flowers"]),
    ("tree", &["tree", "trees"]),
    ("mountain", &["mountain", "mountains"]),
    ("beach", &["beach", "beaches"]),
];

const FRAMING: [&str; 15] = [
    "a", "an", "the", "of", "and", "or", "my", "photo", "photos", "picture", "pictures", "pic",
    "pics", "image", "images",
];

static POSSESSIVE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"['’]s(?-u:\b)").expect("a valid pattern"));
static WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]+").expect("a valid pattern"));

pub fn names() -> impl Iterator<Item = &'static str> {
    SUBJECTS.iter().map(|(subject, _)| *subject)
}

fn subject(word: &str) -> Option<&'static str> {
    SUBJECTS
        .iter()
        .find(|(_, words)| words.contains(&word))
        .map(|(subject, _)| *subject)
}

fn words(text: &str) -> Vec<String> {
    let text = text.to_lowercase();
    let text = POSSESSIVE.replace_all(&text, "");
    WORD.find_iter(&text)
        .map(|word| word.as_str().to_string())
        .collect()
}

/// The subjects a query names when it is only a list of photographable nouns: "photos of cats
/// and dogs" qualifies, "cat training notes" does not.
pub fn visual_subjects(text: &str) -> Option<Vec<&'static str>> {
    let mut subjects: Vec<&str> = words(text)
        .iter()
        .filter(|word| !FRAMING.contains(&word.as_str()))
        .map(|word| subject(word))
        .collect::<Option<_>>()?;
    subjects.sort_unstable();
    subjects.dedup();
    (!subjects.is_empty()).then_some(subjects)
}

/// Whether text, such as an image's title and OCR, names one of the subjects as a whole word.
pub fn mentions_subject(text: &str, subjects: &[&str]) -> bool {
    words(text)
        .iter()
        .any(|word| subject(word).is_some_and(|subject| subjects.contains(&subject)))
}
