//! Color words in a search: "red car" is the word "car", with what shows red first.

use std::collections::{HashMap, HashSet};

use inkling_db::{DbError, LibraryDb};
use inkling_protocol::LibraryCard;

const SHADES: [&str; 5] = ["light", "dark", "bright", "pale", "deep"];
const FILLERS: [&str; 6] = ["and", "or", "&", "the", "a", "an"];

/// Food and material words that only sometimes mean a color (lemon, olive, gold,
/// silver) are left out, so a search for them stays a search for the word.
fn family_of(word: &str) -> Option<&'static str> {
    Some(match word {
        "red" | "crimson" | "scarlet" | "maroon" | "burgundy" => "red",
        "orange" => "orange",
        "yellow" => "yellow",
        "green" => "green",
        "teal" | "cyan" | "turquoise" | "aqua" => "teal",
        "blue" | "navy" | "azure" | "cobalt" => "blue",
        "purple" | "violet" | "lavender" | "lilac" | "mauve" => "purple",
        "pink" | "magenta" | "fuchsia" => "pink",
        "brown" | "beige" | "khaki" => "brown",
        "black" => "black",
        "white" => "white",
        "gray" | "grey" => "gray",
        _ => return None,
    })
}

/// A token lowercased, without its punctuation and digits.
fn bare(token: &str) -> String {
    token
        .chars()
        .filter(|c| c.is_alphabetic() || *c == '&')
        .flat_map(char::to_lowercase)
        .collect()
}

/// The color families a query names, and the rest of its words.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ColorQuery {
    pub families: Vec<&'static str>,
    pub rest: String,
}

impl ColorQuery {
    pub(crate) fn read(query: &str) -> Self {
        let tokens: Vec<&str> = query.split_whitespace().collect();
        let mut families = Vec::new();
        let mut rest = Vec::new();
        for (index, token) in tokens.iter().enumerate() {
            let word = bare(token);
            if let Some(family) = family_of(&word) {
                if !families.contains(&family) {
                    families.push(family);
                }
                continue;
            }
            let shade = SHADES.contains(&word.as_str())
                && tokens
                    .get(index + 1)
                    .is_some_and(|next| family_of(&bare(next)).is_some());
            if !shade {
                rest.push(*token);
            }
        }
        if !families.is_empty() {
            rest.retain(|token| !FILLERS.contains(&bare(token).as_str()));
        }
        Self {
            families,
            rest: rest.join(" "),
        }
    }

    pub(crate) fn only_colors(&self) -> bool {
        !self.families.is_empty() && self.rest.is_empty()
    }

    /// What to search for as text: the other words, or the colors' own names.
    pub(crate) fn words<'a>(&'a self, query: &'a str) -> &'a str {
        if self.families.is_empty() || self.rest.is_empty() {
            query
        } else {
            &self.rest
        }
    }
}

/// The families a card's own words name, so a note titled "red car ideas" counts as red.
fn named(card: &LibraryCard) -> HashSet<&'static str> {
    [
        card.title.as_deref().unwrap_or_default(),
        card.description.as_deref().unwrap_or_default(),
        &card.ocr_text,
    ]
    .iter()
    .flat_map(|text| text.split_whitespace())
    .filter_map(|token| family_of(&bare(token)))
    .collect()
}

/// Moves cards showing or naming more of the asked-for colors up; the rest keep
/// their order below them. A query of only colors also brings in the images that
/// show them.
pub(crate) async fn rank(
    db: &LibraryDb,
    mut cards: Vec<LibraryCard>,
    asked: &ColorQuery,
    limit: u32,
) -> Result<Vec<LibraryCard>, DbError> {
    if asked.families.is_empty() {
        return Ok(cards);
    }
    if asked.only_colors() {
        let had: HashSet<String> = cards.iter().map(|card| card.id.clone()).collect();
        let shown = db.cards_showing_colors(&asked.families, limit).await?;
        cards.extend(shown.into_iter().filter(|card| !had.contains(&card.id)));
    }
    let ids: Vec<&str> = cards.iter().map(|card| card.id.as_str()).collect();
    let measured: HashMap<String, HashSet<String>> = db.colors_shown(&ids, &asked.families).await?;
    cards.sort_by_cached_key(|card| {
        let named = named(card);
        let shown = measured.get(&card.id);
        let score = asked
            .families
            .iter()
            .filter(|family| {
                named.contains(*family) || shown.is_some_and(|shown| shown.contains(**family))
            })
            .count();
        std::cmp::Reverse(score)
    });
    cards.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    Ok(cards)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(query: &str) -> (Vec<&'static str>, String) {
        let asked = ColorQuery::read(query);
        (asked.families, asked.rest)
    }

    #[test]
    fn color_words_are_told_apart_from_the_rest() {
        assert_eq!(read("light blue car"), (vec!["blue"], "car".to_owned()));
        assert_eq!(read("Red and black"), (vec!["red", "black"], String::new()));
        assert_eq!(
            read("black & white"),
            (vec!["black", "white"], String::new())
        );
        assert_eq!(read("navy, grey?"), (vec!["blue", "gray"], String::new()));
        assert_eq!(
            read("the light house"),
            (Vec::new(), "the light house".to_owned())
        );
        assert_eq!(read("lemon tart"), (Vec::new(), "lemon tart".to_owned()));
    }
}
