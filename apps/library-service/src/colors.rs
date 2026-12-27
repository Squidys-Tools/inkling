//! Color words in a search, as `packages/ingestion/src/colors.ts` and `storage/color-search.ts`
//! read them.

use crate::cards::{failed, qualified_columns, select};
use crate::database::Library;
use crate::search::id_list;
use crate::text::words;
use regex::Regex;
use rusqlite::types::Value as Sql;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::LazyLock;

/// The share of an image's pixels a family must cover for the image to count as that color.
const MATCH_COVERAGE: f64 = 0.05;

pub const FAMILIES: [&str; 12] = [
    "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink", "brown", "black",
    "white", "gray",
];

/// Where in `FAMILIES` people would put an sRGB pixel, by its OKLCh lightness, chroma and hue.
pub fn family_of_pixel(red: u8, green: u8, blue: u8) -> usize {
    let [r, g, b] = [red, green, blue].map(|channel| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let lightness = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
    let x = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
    let y = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
    let chroma = x.hypot(y);
    let hue = (y.atan2(x).to_degrees() + 360.0) % 360.0;
    let named = if lightness < 0.22 {
        "black"
    } else if chroma < 0.04 {
        match lightness {
            light if light > 0.9 => "white",
            dark if dark < 0.35 => "black",
            _ => "gray",
        }
    } else if (38.0..100.0).contains(&hue)
        && ((lightness < 0.55 && chroma < 0.17) || (chroma < 0.08 && lightness < 0.85))
    {
        "brown"
    } else {
        match hue {
            hue if !(15.0..345.0).contains(&hue) => {
                if lightness >= 0.45 {
                    "pink"
                } else {
                    "red"
                }
            }
            hue if hue < 20.0 && lightness > 0.64 => "pink",
            hue if hue < 38.0 => "red",
            hue if hue < 85.0 => "orange",
            hue if hue < 115.0 && lightness < 0.65 => "green",
            hue if hue < 115.0 => "yellow",
            hue if hue < 165.0 => "green",
            hue if hue < 215.0 => "teal",
            hue if hue < 275.0 => "blue",
            hue if hue < 320.0 => "purple",
            _ if lightness < 0.5 => "purple",
            _ => "pink",
        }
    };
    FAMILIES
        .iter()
        .position(|family| *family == named)
        .unwrap_or_default()
}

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
    only: Option<&[String]>,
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
               AND (?3 IS NULL OR i.id IN (SELECT value FROM json_each(?3)))
             ORDER BY c.matched DESC, c.coverage DESC, i.updated_at DESC LIMIT ?2",
            qualified_columns()
        );
        let values = vec![Sql::Text(wanted.clone()), Sql::Integer(cap), id_list(only)];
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
