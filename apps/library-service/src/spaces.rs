//! Spaces, as `packages/library/src/storage/spaces.ts` keeps them. A Smart Space is a saved
//! search, or collects the photos of a subject.

use crate::cards::{
    self, clamp_limit, failed, next_cursor, qualified_columns, read_cursor, strings, Reply,
};
use crate::database::{DeletedSpace, Library};
use crate::meaning::{excluded, floats, label, query_vector, subject_prompts, Meaning, Prompts};
use crate::search::{fts_query, search_meaning, Among, IMAGE_MODEL};
use crate::subjects::{mentions_subject, visual_subjects};
use crate::text::{non_empty, trim};
use crate::writes::{begin, invalid, new_id, not_found, now, spaces_changed, text};
use rusqlite::{params, params_from_iter, types::Value as Sql, OptionalExtension, Params};
use serde_json::{json, Map, Value};
use std::rc::Rc;

fn no_space(id: &str) -> String {
    format!("space not found: {id}")
}

fn run(library: &Library, sql: &str, values: impl Params) -> Result<usize, String> {
    library
        .connection
        .prepare_cached(sql)
        .and_then(|mut statement| statement.execute(values))
        .map_err(failed)
}

fn space_kind(library: &Library, id: &str) -> Result<String, String> {
    strings(library, "SELECT kind FROM spaces WHERE id = ?1", [id])?
        .pop()
        .ok_or_else(|| no_space(id))
}

fn space_name(name: &str) -> Result<&str, String> {
    let name = trim(name);
    if name.is_empty() {
        return Err(invalid("space name cannot be empty"));
    }
    // Counted in bytes, whatever the message says.
    if name.len() > 80 {
        return Err(invalid("space name must be at most 80 characters"));
    }
    Ok(name)
}

pub fn smart_query(query: &Value) -> Result<Value, String> {
    let mut kept = Map::new();
    for (field, most) in [("text", 512), ("kind", 32)] {
        let Some(value) = query[field].as_str().map(trim) else {
            continue;
        };
        if value.len() > most {
            return Err(invalid(&format!(
                "{field} must be at most {most} characters"
            )));
        }
        if !value.is_empty() {
            kept.insert(field.into(), json!(value));
        }
    }
    Ok(Value::Object(kept))
}

pub fn space_color(color: Option<&str>) -> &'static str {
    let wanted = non_empty(color).unwrap_or_default().to_lowercase();
    ["blue", "orange", "green", "pink", "purple", "yellow"]
        .into_iter()
        .find(|color| *color == wanted)
        .unwrap_or("blue")
}

pub fn create(library: &Library, input: &Value) -> Reply {
    let name = space_name(text(input, "name").unwrap_or_default())?;
    let kind = text(input, "kind").unwrap_or("smart");
    let query = if kind == "regular" {
        json!({})
    } else {
        smart_query(&input["query"])?
    };
    let id = new_id()?;
    run(
        library,
        "INSERT INTO spaces (id, name, color, query, kind, position, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, (SELECT COALESCE(MAX(position), 0) + 1 FROM spaces), ?6, ?6)",
        params![
            id,
            name,
            space_color(text(input, "color")),
            query.to_string(),
            kind,
            now()
        ],
    )?;
    spaces_changed(library);
    written(library, &id)
}

/// A Space as a write answers with it, which is without its count.
fn written(library: &Library, id: &str) -> Reply {
    library
        .connection
        .query_row(
            "SELECT *, NULL AS item_count FROM spaces WHERE id = ?1",
            [id],
            cards::space,
        )
        .optional()
        .map_err(failed)?
        .ok_or_else(|| no_space(id))
}

pub fn update(library: &Library, input: &Value) -> Reply {
    let id = text(input, "id").unwrap_or_default();
    let query = if input["query"].is_null() {
        None
    } else {
        if space_kind(library, id)? == "regular" {
            return Err(invalid("a Regular Space has no search query to change"));
        }
        Some(smart_query(&input["query"])?.to_string())
    };
    let updated = run(
        library,
        "UPDATE spaces SET name = COALESCE(?1, name), color = COALESCE(?2, color),
         query = COALESCE(?3, query), position = COALESCE(?4, position), updated_at = ?5
         WHERE id = ?6",
        params![
            text(input, "name").map(space_name).transpose()?,
            text(input, "color").map(|color| space_color(Some(color))),
            query,
            input["position"].as_f64(),
            now(),
            id
        ],
    )?;
    if updated == 0 {
        return Err(no_space(id));
    }
    spaces_changed(library);
    written(library, id)
}

/// How many deleted Spaces an undo can still bring back.
const UNDOABLE_DELETES: usize = 5;

pub fn delete(library: &Library, input: &Value) -> Reply {
    let id = text(input, "id").unwrap_or_default();
    let transaction = begin(library)?;
    // Whole rows as JSON, held in memory only, are all that putting them back needs.
    let row = strings(
        library,
        "SELECT json_object('name', name, 'color', color, 'query', query, 'kind', kind,
         'position', position, 'created_at', created_at) FROM spaces WHERE id = ?1",
        [id],
    )?
    .pop()
    .ok_or_else(|| no_space(id))?;
    let items = |table: &str, at: &str| {
        let sql = format!(
            "SELECT json_group_array(json_array(item_id, {at})) FROM {table} WHERE space_id = ?1"
        );
        Ok::<_, String>(strings(library, &sql, [id])?.pop().unwrap_or_default())
    };
    let deleted = DeletedSpace {
        id: id.to_string(),
        row,
        members: items("space_items", "added_at")?,
        excluded: items("space_exclusions", "excluded_at")?,
    };
    for sql in [
        "DELETE FROM space_items WHERE space_id = ?1",
        "DELETE FROM space_exclusions WHERE space_id = ?1",
        "DELETE FROM spaces WHERE id = ?1",
    ] {
        run(library, sql, [id])?;
    }
    transaction.commit().map_err(failed)?;
    let mut undoable = library.deleted_spaces.borrow_mut();
    undoable.push(deleted);
    if undoable.len() > UNDOABLE_DELETES {
        undoable.remove(0);
    }
    drop(undoable);
    spaces_changed(library);
    Ok(Value::Null)
}

pub fn restore(library: &Library, input: &Value) -> Reply {
    let id = text(input, "id").unwrap_or_default();
    let mut undoable = library.deleted_spaces.borrow_mut();
    let at = undoable
        .iter()
        .position(|space| space.id == id)
        .ok_or_else(|| no_space(id))?;
    let saved = &undoable[at];
    let transaction = begin(library)?;
    // A Space created since may hold the old position; equal positions cannot be swapped.
    run(
        library,
        "INSERT INTO spaces (id, name, color, query, kind, position, created_at, updated_at)
         SELECT ?1, ?2 ->> 'name', ?2 ->> 'color', ?2 ->> 'query', ?2 ->> 'kind',
         CASE WHEN EXISTS (SELECT 1 FROM spaces WHERE position = ?2 ->> 'position')
           THEN (SELECT MAX(position) + 1 FROM spaces) ELSE ?2 ->> 'position' END,
         ?2 ->> 'created_at', ?3",
        params![id, saved.row, now()],
    )?;
    for (table, at, items) in [
        ("space_items", "added_at", &saved.members),
        ("space_exclusions", "excluded_at", &saved.excluded),
    ] {
        // Items deleted since the Space was are left out.
        let sql = format!(
            "INSERT INTO {table} (space_id, item_id, {at})
             SELECT ?1, m.value ->> 0, m.value ->> 1 FROM json_each(?2) m
             JOIN items i ON i.id = m.value ->> 0"
        );
        run(library, &sql, params![id, items])?;
    }
    transaction.commit().map_err(failed)?;
    undoable.remove(at);
    drop(undoable);
    spaces_changed(library);
    cards::spaces(library)
}

pub fn swap(library: &Library, input: &Value) -> Reply {
    let first = text(input, "firstId").unwrap_or_default();
    let second = text(input, "secondId").unwrap_or_default();
    let position = |id: &str| {
        library
            .connection
            .query_row("SELECT position FROM spaces WHERE id = ?1", [id], |row| {
                row.get::<_, Sql>(0)
            })
            .optional()
            .map_err(failed)?
            .ok_or_else(|| no_space(id))
    };
    let (was_first, was_second) = (position(first)?, position(second)?);
    if first != second {
        run(
            library,
            "UPDATE spaces SET position = CASE id WHEN ?1 THEN ?4 ELSE ?3 END, updated_at = ?5
             WHERE id IN (?1, ?2)",
            params![first, second, was_first, was_second, now()],
        )?;
    }
    spaces_changed(library);
    cards::spaces(library)
}

/// Adds the items there are to a Space, or takes back that they were kept out of a Smart one.
/// The answer is the ids whose place in the Space changed, which an undo reverses.
fn add(library: &Library, space: &str, items: &str) -> Result<Vec<String>, String> {
    let regular = space_kind(library, space)? == "regular";
    let transaction = begin(library)?;
    let mut moved = strings(
        library,
        "DELETE FROM space_exclusions
         WHERE space_id = ?1 AND item_id IN (SELECT value FROM json_each(?2)) RETURNING item_id",
        [space, items],
    )?;
    if regular {
        moved = strings(
            library,
            "INSERT OR IGNORE INTO space_items (space_id, item_id, added_at)
             SELECT ?1, id, ?3 FROM items WHERE id IN (SELECT value FROM json_each(?2))
             RETURNING item_id",
            params![space, items, now()],
        )?;
    }
    transaction.commit().map_err(failed)?;
    Ok(moved)
}

/// Takes items out of a Space, or keeps them out of a Smart one.
fn take(library: &Library, space: &str, items: &str) -> Result<Vec<String>, String> {
    if space_kind(library, space)? == "regular" {
        return strings(
            library,
            "DELETE FROM space_items
             WHERE space_id = ?1 AND item_id IN (SELECT value FROM json_each(?2))
             RETURNING item_id",
            [space, items],
        );
    }
    strings(
        library,
        "INSERT OR IGNORE INTO space_exclusions (space_id, item_id, excluded_at)
         SELECT ?1, id, ?3 FROM items WHERE id IN (SELECT value FROM json_each(?2))
         RETURNING item_id",
        params![space, items, now()],
    )
}

type Move = fn(&Library, &str, &str) -> Result<Vec<String>, String>;

fn move_one(library: &Library, input: &Value, moves: Move) -> Reply {
    let space = text(input, "spaceId").unwrap_or_default();
    let item = text(input, "itemId").unwrap_or_default();
    space_kind(library, space)?;
    if strings(library, "SELECT id FROM items WHERE id = ?1", [item])?.is_empty() {
        return Err(not_found(item));
    }
    moves(library, space, &json!([item]).to_string())?;
    spaces_changed(library);
    Ok(Value::Null)
}

fn move_many(library: &Library, input: &Value, moves: Move) -> Reply {
    let space = text(input, "spaceId").unwrap_or_default();
    let moved = moves(library, space, &input["itemIds"].to_string())?;
    if !moved.is_empty() {
        spaces_changed(library);
    }
    Ok(json!(moved))
}

pub fn add_item(library: &Library, input: &Value) -> Reply {
    move_one(library, input, add)
}

pub fn remove_item(library: &Library, input: &Value) -> Reply {
    move_one(library, input, take)
}

pub fn add_items(library: &Library, input: &Value) -> Reply {
    move_many(library, input, add)
}

pub fn remove_items(library: &Library, input: &Value) -> Reply {
    move_many(library, input, take)
}

pub fn of_item(library: &Library, input: &Value) -> Reply {
    Ok(json!(strings(
        library,
        "SELECT s.id FROM space_items m JOIN spaces s ON s.id = m.space_id
         WHERE m.item_id = ?1 ORDER BY s.position, s.created_at",
        [text(input, "itemId").unwrap_or_default()],
    )?))
}

pub fn excluding_item(library: &Library, input: &Value) -> Reply {
    Ok(json!(strings(
        library,
        "SELECT space_id FROM space_exclusions WHERE item_id = ?1",
        [text(input, "itemId").unwrap_or_default()],
    )?))
}

/// A Regular Space pages by when each item was added, newest first.
pub fn page(library: &Library, id: &str, payload: &Value, meaning: &Meaning) -> Reply {
    if space_kind(library, id)? == "smart" {
        // A Smart Space is a ranked search: its best matches in one page, and how many there are.
        let (found, total) = smart_matches(library, id, meaning)?;
        let cards = if payload["cursor"].is_null() {
            found
        } else {
            Vec::new()
        };
        return Ok(json!({ "cards": cards, "next": null, "total": total }));
    }
    let limit = clamp_limit(&payload["limit"], 100, 200);
    let after = read_cursor(payload, 2)?;
    let keyset = if after.is_empty() {
        ""
    } else {
        "AND (s.added_at < ?3 OR (s.added_at = ?3 AND i.id > ?4))"
    };
    let sql = format!(
        "SELECT {}, s.added_at FROM space_items s JOIN items i ON i.id = s.item_id
         WHERE s.space_id = ?1 AND i.archived = 0 {keyset}
         ORDER BY s.added_at DESC, i.id LIMIT ?2",
        qualified_columns()
    );
    let values = [Sql::Text(id.to_string()), Sql::Integer(limit + 1)];
    let mut rows = library
        .connection
        .prepare_cached(&sql)
        .and_then(|mut statement| {
            statement
                .query_map(params_from_iter(values.into_iter().chain(after)), |row| {
                    Ok((cards::card(row)?, row.get::<_, i64>("added_at")?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(failed)?;
    let more = rows.len() as i64 > limit;
    rows.truncate(limit as usize);
    let next = next_cursor(more, rows.last(), |(card, added)| {
        json!([added, card["id"]])
    });
    let total: i64 = library
        .connection
        .query_row(
            "SELECT COUNT(*) FROM space_items s JOIN items i ON i.id = s.item_id
             WHERE s.space_id = ?1 AND i.archived = 0",
            [id],
            |row| row.get(0),
        )
        .map_err(failed)?;
    let cards: Vec<Value> = rows.into_iter().map(|(card, _)| card).collect();
    Ok(json!({ "cards": cards, "next": next, "total": total }))
}

const SMART_SPACE_CAP: i64 = 200;

/// A Smart Space's saved search: its text, its kind, and the photo subjects it collects. Those
/// are named by its text or, with no filter at all, by its name.
struct Smart {
    text: Option<String>,
    kind: Option<String>,
    subjects: Option<Vec<&'static str>>,
}

fn smart(library: &Library, id: &str) -> Result<Smart, String> {
    let space = written(library, id)?;
    let field = |name: &str| non_empty(space["query"][name].as_str()).map(String::from);
    let (text, kind) = (field("text"), field("kind"));
    let named = text.as_deref().or(space["name"].as_str());
    let subjects = visual_subjects(named.unwrap_or_default()).filter(|_| kind.is_none());
    Ok(Smart {
        text,
        kind,
        subjects,
    })
}

/// What the models make of a Smart Space's search. Nothing for any other Space, or for none.
pub async fn meaning(library: &Rc<Library>, id: Option<&str>) -> Result<Meaning, String> {
    let Some(id) = id else {
        return Ok(Meaning::default());
    };
    if space_kind(library, id)? != "smart" {
        return Ok(Meaning::default());
    }
    let smart = smart(library, id)?;
    Ok(if smart.subjects.is_some() {
        Meaning {
            subjects: subject_prompts(library).await,
            query: None,
        }
    } else {
        Meaning {
            query: query_vector(library, &smart.text.unwrap_or_default()).await,
            subjects: None,
        }
    })
}

/// Photos of a subject, nearest first, and then those only their words can speak for.
fn subject_matches(
    library: &Library,
    id: &str,
    wanted: &[&str],
    prompts: Option<&Prompts>,
) -> Result<(Vec<Value>, usize), String> {
    let mut statement = library
        .connection
        .prepare_cached(
            "SELECT i.id, coalesce(i.title, '') || ' ' || coalesce(i.description, '') || ' ' || i.ocr_text,
             e.dimension, e.vector
             FROM items i LEFT JOIN item_embeddings e
               ON e.item_id = i.id AND e.kind = 'image' AND e.model = ?2
             WHERE i.archived = 0 AND i.kind = 'image' AND NOT EXISTS (
               SELECT 1 FROM space_exclusions x WHERE x.space_id = ?1 AND x.item_id = i.id)
             ORDER BY i.updated_at DESC, i.created_at DESC",
        )
        .map_err(failed)?;
    let mut rows = statement.query([id, IMAGE_MODEL]).map_err(failed)?;
    let (mut shown, mut said) = (Vec::new(), Vec::new());
    while let Some(row) = rows.next().map_err(failed)? {
        let item: String = row.get(0).map_err(failed)?;
        let shows = prompts.and_then(|prompts| {
            let vector = row.get_ref(3).ok()?.as_blob().ok()?;
            let length: i64 = row.get(2).ok()?;
            let image: Vec<f32> = floats(vector).collect();
            (vector.len() as i64 == length * 4).then(|| label(&image, prompts))?
        });
        // Words count only where the pixels cannot be judged: a screenshot named cat.png is no
        // photo of a cat.
        match shows {
            Some((label, score)) if wanted.contains(&label) => shown.push((score, item)),
            Some(_) => {}
            None => {
                let words: String = row.get(1).map_err(failed)?;
                if mentions_subject(&words, wanted) {
                    said.push(item);
                }
            }
        }
    }
    shown.sort_by(|left, right| right.0.total_cmp(&left.0));
    let mut ids: Vec<String> = shown.into_iter().map(|(_, id)| id).chain(said).collect();
    let total = ids.len();
    ids.truncate(SMART_SPACE_CAP as usize);
    Ok((cards::in_order(library, &ids)?, total))
}

/// `smartMatches`: the cards a Smart Space shows, and how many items match.
fn smart_matches(
    library: &Library,
    id: &str,
    meaning: &Meaning,
) -> Result<(Vec<Value>, usize), String> {
    let smart = smart(library, id)?;
    if let Some(wanted) = &smart.subjects {
        return subject_matches(library, id, wanted, meaning.subjects.as_deref());
    }
    let (text, kind) = (
        smart.text.as_deref(),
        smart.kind.map(|kind| kind.to_lowercase()),
    );
    if let (Some(text), Some(vector)) = (text, &meaning.query) {
        let excluded = excluded(library, id)?;
        let among = Among {
            excluded: &excluded,
            only: None,
        };
        let mut found = search_meaning(library, text, SMART_SPACE_CAP, Some(vector), among)?;
        found.retain(|card| {
            let is = card["kind"].as_str().unwrap_or_default();
            match kind.as_deref() {
                None => true,
                Some("article") => is == "url" || is == "article",
                Some(kind) => is.to_ascii_lowercase() == kind,
            }
        });
        let total = found.len();
        return Ok((found, total));
    }
    let mut clauses = vec![
        "i.archived = 0 AND NOT EXISTS (
        SELECT 1 FROM space_exclusions x WHERE x.space_id = ?1 AND x.item_id = i.id)",
    ];
    let mut values = vec![Sql::Text(id.to_string())];
    if let Some(words) = text.map(fts_query) {
        if words.is_empty() {
            return Ok((Vec::new(), 0));
        }
        clauses.push("i.rowid IN (SELECT rowid FROM items_fts WHERE items_fts MATCH ?2)");
        values.push(Sql::Text(words));
    }
    let of_kind = format!("lower(i.kind) = ?{}", values.len() + 1);
    match kind {
        None => {}
        Some(kind) if kind == "article" => clauses.push("i.kind IN ('url', 'article')"),
        Some(kind) => {
            clauses.push(&of_kind);
            values.push(Sql::Text(kind));
        }
    }
    let matching = clauses.join(" AND ");
    let total: i64 = library
        .connection
        .query_row(
            &format!("SELECT COUNT(*) FROM items i WHERE {matching}"),
            params_from_iter(values.iter()),
            |row| row.get(0),
        )
        .map_err(failed)?;
    let sql = format!(
        "SELECT {} FROM items i WHERE {matching}
         ORDER BY i.updated_at DESC, i.created_at DESC LIMIT {SMART_SPACE_CAP}",
        qualified_columns()
    );
    Ok((cards::select(library, &sql, values)?, total as usize))
}

/// The ids of the items a Space shows. A Smart Space runs its search.
pub async fn item_ids(library: &Rc<Library>, id: &str) -> Result<Vec<String>, String> {
    if space_kind(library, id)? == "regular" {
        return strings(
            library,
            "SELECT item_id FROM space_items WHERE space_id = ?1",
            [id],
        );
    }
    let meaning = meaning(library, Some(id)).await?;
    let (cards, _) = smart_matches(library, id, &meaning)?;
    let ids = cards.iter().filter_map(|card| card["id"].as_str());
    Ok(ids.map(String::from).collect())
}

/// Distinct cards in random order, from the library or from one Space. A Smart Space draws from
/// the matches it shows.
pub fn shuffle(library: &Library, input: &Value, meaning: &Meaning) -> Reply {
    let limit = clamp_limit(&input["limit"], 20, 100);
    let ids = match text(input, "spaceId") {
        None => strings(
            library,
            "SELECT id FROM items WHERE archived = 0 ORDER BY random() LIMIT ?1",
            [limit],
        )?,
        Some(id) if space_kind(library, id)? == "smart" => {
            let ids: Vec<Value> = smart_matches(library, id, meaning)?
                .0
                .into_iter()
                .map(|card| card["id"].clone())
                .collect();
            strings(
                library,
                "SELECT value FROM json_each(?1) ORDER BY random() LIMIT ?2",
                params![json!(ids).to_string(), limit],
            )?
        }
        Some(id) => strings(
            library,
            "SELECT i.id FROM space_items s JOIN items i ON i.id = s.item_id
             WHERE s.space_id = ?1 AND i.archived = 0 ORDER BY random() LIMIT ?2",
            params![id, limit],
        )?,
    };
    Ok(json!(cards::in_order(library, &ids)?))
}
