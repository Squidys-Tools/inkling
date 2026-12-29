//! Which Smart Spaces collect photos of a subject ("Cats"). Matches
//! `packages/inkling-library-core/src/web/photo-subjects.ts`, so a Space means the
//! same thing in the app and in the web preview.

pub(crate) const SUBJECT_WORDS: [(&str, &[&str]); 10] = [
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

const FRAMING: [&str; 13] = [
    "a", "an", "the", "of", "and", "or", "my", "photo", "photos", "picture", "pictures", "pic",
    "pics",
];

fn words(text: &str) -> Vec<String> {
    let lower = text.to_lowercase().replace("'s ", " ").replace("’s ", " ");
    lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn subject_of(word: &str) -> Option<&'static str> {
    SUBJECT_WORDS
        .iter()
        .find(|(_, words)| words.contains(&word))
        .map(|(subject, _)| *subject)
}

/// The subjects `text` names when it is only a list of photographable nouns:
/// "Cats" and "photos of cats and dogs" qualify, "cat training notes" does not.
pub fn visual_subjects(text: &str) -> Option<Vec<&'static str>> {
    let nouns: Vec<String> = words(text)
        .into_iter()
        .filter(|word| !FRAMING.contains(&word.as_str()) && word != "image" && word != "images")
        .collect();
    if nouns.is_empty() {
        return None;
    }
    let mut subjects = Vec::new();
    for noun in &nouns {
        let subject = subject_of(noun)?;
        if !subjects.contains(&subject) {
            subjects.push(subject);
        }
    }
    Some(subjects)
}

/// Whether text, such as an image's title and OCR, names one of the subjects as a
/// whole word: the match for photos with no image vector to judge them by.
pub fn mentions_subject(text: &str, subjects: &[&str]) -> bool {
    words(text)
        .iter()
        .any(|word| subject_of(word).is_some_and(|subject| subjects.contains(&subject)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_lists_of_photographable_nouns_name_subjects() {
        assert_eq!(visual_subjects("Cats"), Some(vec!["cat"]));
        assert_eq!(
            visual_subjects("photos of my dog's puppies and images of cats"),
            Some(vec!["dog", "cat"])
        );
        assert_eq!(visual_subjects("cat training notes"), None);
        assert_eq!(visual_subjects("photos"), None);
        assert!(mentions_subject("Kitten.png", &["cat"]));
        assert!(!mentions_subject("category", &["cat"]));
    }
}
