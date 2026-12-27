//! Search, as `packages/library/src/storage/search.ts` does it: the words the library holds first,
//! and then what `meaning.rs` finds.

use crate::cards::{clamp_limit, failed, qualified_columns, select, Reply};
use crate::colors::{color_query, search_by_color};
use crate::database::Library;
use crate::meaning::{self, near, photos, prefetch, query_vector};
use crate::text::{trim, words};
use crate::typos;
use crate::writes::{invalid, text};
use rusqlite::{params, types::Value as Sql, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::rc::Rc;

pub const TEXT_MODEL: &str = "nomic-embed-text-v1.5";
/// Vectors made another way carry another name, and are made again.
pub const IMAGE_MODEL: &str = "nomic-embed-vision-v1.5-sharp";

/// Unknown words of one query that are looked up for a correction.
const MOST_SCANNED_WORDS: usize = 4;
/// `instantSearchLimit` in `packages/contracts/src/search.ts`.
const INSTANT_LIMIT: i64 = 48;

/// Each word is one quoted FTS5 string, so operators and punctuation in it stay literal. The last
/// word may still be half typed, so it also matches as a prefix, once it is long enough that the
/// prefix still narrows the library.
fn terms(query: &str) -> Vec<(String, String)> {
    let mut terms: Vec<(String, String)> = words(query)
        .map(|word| word.replace('"', ""))
        .filter(|word| !word.is_empty())
        .map(|word| (format!("\"{word}\""), word))
        .collect();
    if let Some((term, word)) = terms.last_mut() {
        if word.chars().nth(1).is_some() {
            term.push('*');
        }
    }
    terms
}

fn joined(terms: &[(String, String)], between: &str) -> String {
    let terms: Vec<&str> = terms.iter().map(|(term, _)| term.as_str()).collect();
    terms.join(between)
}

pub fn fts_query(query: &str) -> String {
    joined(&terms(query), " ")
}

/// Each query word the index lacks becomes an OR of its nearest indexed words. fts5vocab reads the
/// doclist of every term it scans, so the scan covers only terms sharing the word's first two
/// letters, and runs only for an unknown word in a query that matched nothing.
fn correct_typos(library: &Library, terms: &[(String, String)]) -> Result<Option<String>, String> {
    let mut parts = Vec::new();
    let (mut scans, mut corrected) = (0, false);
    for (term, word) in terms {
        parts.push(term.clone());
        let folded = typos::fold(word);
        let Some(within) = typos::tolerance(&folded).filter(|_| scans < MOST_SCANNED_WORDS) else {
            continue;
        };
        let known = library
            .connection
            .query_row(
                "SELECT 1 FROM items_fts WHERE items_fts MATCH ?1 LIMIT 1",
                [term],
                |_| Ok(()),
            )
            .optional()
            .map_err(failed)?;
        if known.is_some() {
            continue;
        }
        scans += 1;
        let after = char::from_u32(u32::from(within.second) + 1).unwrap_or(char::MAX);
        let near = library
            .connection
            .prepare_cached(
                "SELECT term, doc FROM items_fts_vocab WHERE term >= ?1 AND term < ?2
                 AND length(term) BETWEEN ?3 AND ?4",
            )
            .and_then(|mut statement| {
                let range = params![
                    String::from_iter([within.first, within.second]),
                    String::from_iter([within.first, after]),
                    (within.length - within.distance) as i64,
                    (within.length + within.distance) as i64
                ];
                statement
                    .query_map(range, |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()
            })
            .map_err(failed)?;
        let nearest = typos::nearest(&folded, &within, near);
        if !nearest.is_empty() {
            corrected = true;
            let any: Vec<String> = nearest.iter().map(|term| format!("\"{term}\"")).collect();
            *parts.last_mut().expect("the part just added") = format!("({})", any.join(" OR "));
        }
    }
    // FTS5 ANDs a parenthesized group with its neighbours only through an explicit AND.
    Ok(corrected.then(|| parts.join(" AND ")))
}

/// The items a search may find.
#[derive(Clone, Copy, Default)]
pub struct Among<'a> {
    pub excluded: &'a [String],
    /// When given, no others.
    pub only: Option<&'a [String]>,
}

/// `ids` as SQL's `json_each` takes them, null when there are none given.
pub fn id_list(ids: Option<&[String]>) -> Sql {
    ids.map_or(Sql::Null, |ids| Sql::Text(json!(ids).to_string()))
}

pub fn search_words(
    library: &Library,
    query: &str,
    cap: i64,
    among: Among,
) -> Result<Vec<Value>, String> {
    let columns = qualified_columns();
    let (excluded, only) = (id_list(Some(among.excluded)), id_list(among.only));
    let allowed = "i.archived = 0 AND i.id NOT IN (SELECT value FROM json_each(?2))
         AND (?3 IS NULL OR i.id IN (SELECT value FROM json_each(?3)))";
    let newest = "ORDER BY i.updated_at DESC, i.created_at DESC LIMIT ?1";
    if trim(query).is_empty() {
        let sql = format!("SELECT {columns} FROM items i WHERE {allowed} {newest}");
        return select(library, &sql, vec![Sql::Integer(cap), excluded, only]);
    }
    let terms = terms(query);
    if terms.is_empty() {
        return Ok(Vec::new());
    }
    // Filtering items by an index rowid set lets SQLite walk idx_items_active_updated and stop at
    // the limit. Joining each match first reads every match's whole row, metadata included.
    let sql = format!(
        "SELECT {columns} FROM items i WHERE {allowed}
         AND i.rowid IN (SELECT rowid FROM items_fts WHERE items_fts MATCH ?4) {newest}"
    );
    let matching = |found: String| {
        let values = vec![
            Sql::Integer(cap),
            excluded.clone(),
            only.clone(),
            Sql::Text(found),
        ];
        select(library, &sql, values)
    };
    let found = matching(joined(&terms, " "))?;
    if found.is_empty() {
        return match correct_typos(library, &terms)? {
            Some(corrected) => matching(corrected),
            None => Ok(found),
        };
    }
    // Titles that hold the words as typed come first, then every other match, newest first.
    let mut cards = matching(format!("title : ({})", joined(&terms, " + ")))?;
    let titled: HashSet<String> = cards.iter().map(|card| card["id"].to_string()).collect();
    cards.extend(
        found
            .into_iter()
            .filter(|card| !titled.contains(&card["id"].to_string())),
    );
    cards.truncate(cap as usize);
    Ok(cards)
}

/// Matches by words keep their order, and those by meaning alone follow, so the second pass of a
/// search never moves a card the first already showed.
pub fn search_meaning(
    library: &Library,
    query: &str,
    cap: i64,
    vector: Option<&[f64]>,
    among: Among,
) -> Result<Vec<Value>, String> {
    let mut cards = search_words(library, query, cap, among)?;
    if let Some(vector) = vector.filter(|_| !trim(query).is_empty()) {
        let ids = cards.iter().filter_map(|card| card["id"].as_str());
        let besides = ids.map(String::from).chain(among.excluded.iter().cloned());
        let more = near(
            library,
            vector,
            &besides.collect(),
            among.only,
            cap as usize,
        )?;
        cards.extend(more);
        cards.truncate(cap as usize);
    }
    Ok(cards)
}

pub async fn search(library: &Rc<Library>, input: &Value) -> Reply {
    let query = text(input, "query").unwrap_or_default();
    let cap = clamp_limit(&input["limit"], 100, 200);
    // Sent per keystroke: the words only, and no color pass.
    if input["instant"] == true {
        let (families, rest) = color_query(query);
        let said = if rest.is_empty() { query } else { &rest };
        return Ok(json!(if families.is_empty() {
            search_words(library, said, cap.min(INSTANT_LIMIT), Among::default())?
        } else {
            Vec::new()
        }));
    }
    let found = find(library, query, cap, input["semantic"] != false, None);
    Ok(json!(found.await?))
}

/// The app's own search, over `only` when it is given.
pub async fn find(
    library: &Rc<Library>,
    query: &str,
    cap: i64,
    by_meaning: bool,
    only: Option<&[String]>,
) -> Result<Vec<Value>, String> {
    // "red car" searches its text for "car" and ranks red cars first. The models still read all
    // of it.
    let (families, rest) = color_query(query);
    let said = if rest.is_empty() { query } else { &rest };
    let among = Among {
        excluded: &[],
        only,
    };
    let cards = if !by_meaning {
        // The pass that ranks by meaning follows, and finds this waiting.
        prefetch(library, query);
        search_words(library, said, cap, among)?
    } else {
        let (vector, photos) = tokio::join!(
            query_vector(library, query),
            photos(library, query, only, cap as usize)
        );
        let vector = vector.as_ref().map(|vector| vector.as_slice());
        let mut cards = search_meaning(library, said, cap, vector, among)?;
        cards.extend(photos?);
        let mut seen = HashSet::new();
        cards.retain(|card| seen.insert(card["id"].to_string()));
        cards.truncate(cap as usize);
        cards
    };
    if families.is_empty() {
        return Ok(cards);
    }
    search_by_color(library, cards, &families, rest.is_empty(), only, cap)
}

/// The items whose stored vectors are nearest this one's. Vectors made by an older model are not
/// comparable.
pub fn similar(library: &Library, input: &Value) -> Reply {
    let id = text(input, "id").unwrap_or_default();
    let (by, model) = if input["by"] == "image" {
        ("image", IMAGE_MODEL)
    } else {
        ("text", TEXT_MODEL)
    };
    let source: Option<(i64, Vec<u8>)> = library
        .connection
        .query_row(
            "SELECT dimension, vector FROM item_embeddings
             WHERE item_id = ?1 AND kind = ?2 AND model = ?3",
            [id, by, model],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(failed)?;
    let Some((dimension, vector)) = source else {
        return Ok(json!([]));
    };
    if vector.len() as i64 != dimension * 4 {
        return Err(invalid(&format!(
            "stored {by} embedding dimension does not match its vector"
        )));
    }
    let cap = clamp_limit(&input["limit"], 12, 50) as usize;
    Ok(json!(meaning::similar(
        library,
        id,
        by == "image",
        &vector,
        cap
    )?))
}
