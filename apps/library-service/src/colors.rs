//! Color words in a search, as `packages/ingestion/src/colors.ts` and `storage/color-search.ts`
//! read them.

use crate::cards::{failed, qualified_columns, select};
use crate::database::Library;
use crate::text::words;
use regex::Regex;
use rusqlite::types::Value as Sql;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::LazyLock;

/// The share of an image's pixels a family must cover for the image to count as that color.
const MATCH_COVERAGE: f64 = 0.05;

/// Food and material words that only sometimes mean a color are left out.
fn family(word: &str) -> Option<&'static str> {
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

pub fn is_family(name: &str) -> bool {
    family(name) == Some(name)
}

static NOT_IN_WORDS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[^\p{L}&]").expect("a valid pattern"));

fn bare(token: &str) -> String {
    NOT_IN_WORDS
        .replace_all(&token.to_lowercase(), "")
        .into_owned()
}

/// The color families a query names, and the rest of its words to search as text: "light blue
/// car" is blue plus "car", and "red and black" is only colors.
pub fn color_query(query: &str) -> (Vec<&'static str>, String) {
    let tokens: Vec<(&str, String)> = words(query).map(|token| (token, bare(token))).collect();
    let mut families = Vec::new();
    let mut rest = Vec::new();
    for (index, (token, word)) in tokens.iter().enumerate() {
        if let Some(family) = family(word) {
            if !families.contains(&family) {
                families.push(family);
            }
            continue;
        }
        let shades_a_color = matches!(word.as_str(), "light" | "dark" | "bright" | "pale" | "deep")
            && tokens
                .get(index + 1)
                .is_some_and(|(_, next)| family(next).is_some());
        if !shades_a_color {
            rest.push((*token, word));
        }
    }
    if !families.is_empty() {
        rest.retain(|(_, word)| !matches!(word.as_str(), "and" | "or" | "&" | "the" | "a" | "an"));
    }
    let rest: Vec<&str> = rest.into_iter().map(|(token, _)| token).collect();
    (families, rest.join(" "))
}

/// Reranks search results by the colors a query names. A query of only colors also brings in the
/// images that show them most, after any card whose words name them.
pub fn search_by_color(
    library: &Library,
    mut cards: Vec<Value>,
    families: &[&str],
    only_colors: bool,
    cap: i64,
) -> Result<Vec<Value>, String> {
    let wanted = json!(families).to_string();
    if only_colors {
        let sql = format!(
            "SELECT {} FROM items i
             JOIN (SELECT item_id, COUNT(*) AS matched, SUM(coverage) AS coverage FROM item_colors
               WHERE family IN (SELECT value FROM json_each(?1)) AND coverage >= {MATCH_COVERAGE}
               GROUP BY item_id) c ON c.item_id = i.id
             WHERE i.archived = 0
             ORDER BY c.matched DESC, c.coverage DESC, i.updated_at DESC LIMIT ?2",
            qualified_columns()
        );
        let values = vec![Sql::Text(wanted.clone()), Sql::Integer(cap)];
        cards.extend(select(library, &sql, values)?);
        let mut seen = HashSet::new();
        cards.retain(|card| seen.insert(card["id"].to_string()));
    }
    let ids: Vec<&Value> = cards.iter().map(|card| &card["id"]).collect();
    let measured = library
        .connection
        .prepare_cached(&format!(
            "SELECT item_id, family FROM item_colors WHERE coverage >= {MATCH_COVERAGE}
             AND family IN (SELECT value FROM json_each(?1))
             AND item_id IN (SELECT value FROM json_each(?2))"
        ))
        .and_then(|mut statement| {
            statement
                .query_map([wanted, json!(ids).to_string()], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })?
                .collect::<rusqlite::Result<HashSet<(String, String)>>>()
        })
        .map_err(failed)?;
    let score = |card: &Value| {
        let text = |name: &str| card[name].as_str().unwrap_or_default().to_string();
        let said = [text("title"), text("description"), text("ocrText")].join(" ");
        let named: Vec<_> = words(&said)
            .filter_map(|word| family(&bare(word)))
            .collect();
        families
            .iter()
            .filter(|family| {
                named.contains(family) || measured.contains(&(text("id"), family.to_string()))
            })
            .count()
    };
    // The sort keeps the order of cards that show as many of the colors.
    cards.sort_by_cached_key(|card| std::cmp::Reverse(score(card)));
    cards.truncate(cap as usize);
    Ok(cards)
}
