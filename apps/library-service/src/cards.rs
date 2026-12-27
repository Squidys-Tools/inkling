//! The library's reads, answering as `packages/library/src/storage` does.

use crate::database::Library;
use crate::meaning::Meaning;
use crate::text::{read_json, trim};
use rusqlite::{params_from_iter, types::Value as Sql, OptionalExtension, Params, Row};
use serde_json::{json, Map, Value};

pub type Reply = Result<Value, String>;

pub const ITEM_COLUMNS: &str = "id, kind, title, description, source_url, source_label,
  local_asset_path, thumbnail_path, ocr_text, metadata, created_at, updated_at, archived";

const CARD_METADATA_FIELDS: [&str; 8] = [
    "social",
    "imageUrls",
    "imageDimensions",
    "leadImagePath",
    "mediaWidth",
    "mediaHeight",
    "mediaAspectRatio",
    "pdfPageCount",
];

/// `isSampleSql` in `storage/shared.ts`, which a partial index repeats.
pub const IS_SAMPLE: &str =
    "(CASE WHEN json_valid(metadata) THEN json_extract(metadata, '$.sample') END) = 1";

pub fn failed(error: rusqlite::Error) -> String {
    error.to_string()
}

/// The first `length` UTF-16 units, the unit JavaScript counts in, never half a character.
pub fn utf16_prefix(text: &str, length: usize) -> &str {
    let mut units = 0;
    for (at, c) in text.char_indices() {
        units += c.len_utf16();
        if units > length {
            return &text[..at];
        }
    }
    text
}

/// A shape to decode by, standing for the Effect schema of the same value.
enum Shape {
    Text,
    Number,
    Boolean,
    One(&'static [&'static str]),
    Nullable(&'static Shape),
    List(&'static Shape),
    /// Each field's name, whether it must be there, and its shape.
    Record(&'static [(&'static str, bool, &'static Shape)]),
}

/// `value` with only the shape's fields, or `None` when it does not have that shape.
fn decode(value: &Value, shape: &Shape) -> Option<Value> {
    match shape {
        Shape::Text => value.is_string().then(|| value.clone()),
        Shape::Number => value.is_number().then(|| value.clone()),
        Shape::Boolean => value.is_boolean().then(|| value.clone()),
        Shape::One(choices) => choices.contains(&value.as_str()?).then(|| value.clone()),
        Shape::Nullable(inner) => {
            if value.is_null() {
                Some(Value::Null)
            } else {
                decode(value, inner)
            }
        }
        Shape::List(inner) => value
            .as_array()?
            .iter()
            .map(|entry| decode(entry, inner))
            .collect(),
        Shape::Record(fields) => {
            let object = value.as_object()?;
            let mut decoded = Map::new();
            for (name, required, shape) in *fields {
                match object.get(*name) {
                    Some(value) => {
                        decoded.insert((*name).to_string(), decode(value, shape)?);
                    }
                    None if *required => return None,
                    None => {}
                }
            }
            Some(Value::Object(decoded))
        }
    }
}

// `XPost` in `packages/contracts/src/jobs.ts`.
const TEXT: &Shape = &Shape::Text;
const NUMBER: &Shape = &Shape::Number;
const BOOLEAN: &Shape = &Shape::Boolean;
const DATE: &Shape = &Shape::Nullable(TEXT);
const VERIFIED: &Shape = &Shape::One(&["blue", "business", "government"]);
const ENTITIES: &Shape = &Shape::List(&Shape::Record(&[
    (
        "kind",
        true,
        &Shape::One(&["url", "mention", "hashtag", "cashtag"]),
    ),
    ("start", true, NUMBER),
    ("end", true, NUMBER),
    ("url", false, TEXT),
]));
const MEDIA: &Shape = &Shape::List(&Shape::Record(&[
    ("kind", true, &Shape::One(&["photo", "video", "gif"])),
    ("url", true, TEXT),
    ("width", true, NUMBER),
    ("height", true, NUMBER),
    ("alt", false, TEXT),
    ("durationSeconds", false, NUMBER),
    ("path", false, TEXT),
]));
const QUOTE: &Shape = &Shape::Record(&[
    ("postId", true, TEXT),
    ("postUrl", true, TEXT),
    ("authorName", false, TEXT),
    ("authorHandle", false, TEXT),
    ("verified", false, VERIFIED),
    ("avatarUrl", false, TEXT),
    ("avatarPath", false, TEXT),
    ("squareAvatar", false, BOOLEAN),
    ("text", true, TEXT),
    ("entities", false, ENTITIES),
    ("media", false, MEDIA),
    ("publishedDate", false, DATE),
]);
const LINK_CARD: &Shape = &Shape::Record(&[
    ("url", true, TEXT),
    ("domain", false, TEXT),
    ("title", false, TEXT),
    ("description", false, TEXT),
    ("imageUrl", false, TEXT),
    ("imageWidth", false, NUMBER),
    ("imageHeight", false, NUMBER),
    ("imagePath", false, TEXT),
    ("large", true, BOOLEAN),
]);
const X_POST: &Shape = &Shape::Record(&[
    ("provider", true, &Shape::One(&["x"])),
    ("postUrl", true, TEXT),
    ("postId", true, TEXT),
    ("embedHtml", false, TEXT),
    ("authorUrl", false, TEXT),
    ("text", false, TEXT),
    ("publishedDate", false, DATE),
    ("width", false, &Shape::Nullable(NUMBER)),
    ("authorName", false, TEXT),
    ("authorHandle", false, TEXT),
    ("verified", false, VERIFIED),
    ("avatarUrl", false, TEXT),
    ("avatarPath", false, TEXT),
    ("squareAvatar", false, BOOLEAN),
    ("entities", false, ENTITIES),
    ("media", false, MEDIA),
    ("quote", false, QUOTE),
    ("linkCard", false, LINK_CARD),
    (
        "poll",
        false,
        &Shape::Record(&[
            (
                "choices",
                true,
                &Shape::List(&Shape::Record(&[
                    ("label", true, TEXT),
                    ("votes", false, NUMBER),
                ])),
            ),
            ("endsAt", false, TEXT),
            ("final", true, BOOLEAN),
        ]),
    ),
    (
        "replyTo",
        false,
        &Shape::Record(&[("postId", false, TEXT), ("handle", false, TEXT)]),
    ),
]);

/// A post item's X metadata, or `None` for anything else.
pub fn x_post(metadata: &Value) -> Option<Value> {
    decode(metadata.get("social")?, X_POST)
}

fn pick(from: &Value, names: &[&str]) -> Map<String, Value> {
    names
        .iter()
        .filter_map(|name| Some(((*name).to_string(), from.get(*name)?.clone())))
        .collect()
}

/// Puts the post's text into `card`, cut to `length`, with the entities that survive.
fn clip(card: &mut Map<String, Value>, post: &Value, length: usize) {
    let Some(text) = post["text"].as_str() else {
        return;
    };
    let kept = utf16_prefix(text, length);
    card.insert("text".into(), json!(kept));
    let Some(entities) = post["entities"].as_array() else {
        return;
    };
    if kept.len() == text.len() {
        card.insert("entities".into(), json!(entities));
        return;
    }
    let end = kept.encode_utf16().count() as f64;
    let within: Vec<&Value> = entities
        .iter()
        .filter(|entity| entity["end"].as_f64().is_some_and(|at| at <= end))
        .collect();
    if !within.is_empty() {
        card.insert("entities".into(), json!(within));
    }
}

/// The library's own copies only: X's URL never reaches the card.
fn local_media(post: &Value, most: usize) -> Option<Value> {
    let media = post["media"].as_array()?;
    Some(
        media
            .iter()
            .filter(|entry| entry["path"].as_str().is_some_and(|path| !path.is_empty()))
            .take(most)
            .map(|entry| {
                let mut kept = pick(entry, &["kind", "width", "height", "path"]);
                if entry["durationSeconds"].as_f64().is_some_and(|s| s != 0.0) {
                    kept.insert("durationSeconds".into(), entry["durationSeconds"].clone());
                }
                Value::Object(kept)
            })
            .collect(),
    )
}

/// `xPostCard` in `packages/ingestion/src/x-post-card.ts`.
fn x_post_card(post: &Value) -> Value {
    let mut card = pick(
        post,
        &[
            "provider",
            "postUrl",
            "postId",
            "authorName",
            "authorHandle",
            "verified",
            "avatarPath",
            "squareAvatar",
            "publishedDate",
            "poll",
            "replyTo",
        ],
    );
    clip(&mut card, post, 1_000);
    if let Some(media) = local_media(post, usize::MAX) {
        card.insert("media".into(), media);
    }
    if let Some(quote) = post.get("quote") {
        let mut kept = pick(
            quote,
            &[
                "postId",
                "postUrl",
                "authorName",
                "authorHandle",
                "verified",
                "avatarPath",
                "squareAvatar",
                "publishedDate",
            ],
        );
        clip(&mut kept, quote, 400);
        if let Some(media) = local_media(quote, 1) {
            kept.insert("media".into(), media);
        }
        card.insert("quote".into(), Value::Object(kept));
    }
    if let Some(link) = post.get("linkCard") {
        let kept = pick(
            link,
            &[
                "url",
                "domain",
                "title",
                "imageWidth",
                "imageHeight",
                "imagePath",
                "large",
            ],
        );
        card.insert("linkCard".into(), Value::Object(kept));
    }
    Value::Object(card)
}

/// `itemFromRow` and `cardItem` in `storage/rows.ts`.
pub fn card(row: &Row) -> rusqlite::Result<Value> {
    let kind: String = row.get("kind")?;
    let metadata: Value =
        read_json(row.get::<_, String>("metadata")?.as_bytes()).unwrap_or(Value::Null);
    let mut fields = pick(&metadata, &CARD_METADATA_FIELDS);
    if let Some(post) = x_post(&metadata) {
        fields.insert("social".into(), x_post_card(&post));
    }
    if kind == "book" {
        if metadata["author"].is_string() {
            fields.insert("author".into(), metadata["author"].clone());
        }
        if metadata["book"]["pages"].is_number() {
            fields.insert("book".into(), json!({ "pages": metadata["book"]["pages"] }));
        }
    }
    let ocr_text: String = row.get("ocr_text")?;
    // Null, not left out, when there is none: what the TypeScript server sends.
    let palette = metadata["palette"].as_array();
    Ok(json!({
        "id": row.get::<_, String>("id")?,
        "kind": kind,
        "title": row.get::<_, Option<String>>("title")?,
        "description": row.get::<_, Option<String>>("description")?,
        "sourceUrl": row.get::<_, Option<String>>("source_url")?,
        "sourceLabel": row.get::<_, Option<String>>("source_label")?,
        "localAssetPath": row.get::<_, Option<String>>("local_asset_path")?,
        "thumbnailPath": row.get::<_, Option<String>>("thumbnail_path")?,
        "palette": palette,
        "ocrText": utf16_prefix(trim(&ocr_text), 180),
        "metadata": fields,
        "createdAt": row.get::<_, i64>("created_at")?,
        "updatedAt": row.get::<_, i64>("updated_at")?,
        "archived": row.get::<_, i64>("archived")? != 0,
        "hasArticleContent": metadata["html"].as_str().is_some_and(|html| !trim(html).is_empty()),
    }))
}

pub fn select(library: &Library, sql: &str, values: Vec<Sql>) -> Result<Vec<Value>, String> {
    let mut statement = library.connection.prepare_cached(sql).map_err(failed)?;
    let rows = statement
        .query_map(params_from_iter(values), card)
        .map_err(failed)?;
    rows.collect::<rusqlite::Result<_>>().map_err(failed)
}

/// The first column of every row, as text.
pub fn strings(library: &Library, sql: &str, values: impl Params) -> Result<Vec<String>, String> {
    library
        .connection
        .prepare_cached(sql)
        .and_then(|mut statement| statement.query_map(values, |row| row.get(0))?.collect())
        .map_err(failed)
}

fn count(library: &Library, sql: &str, values: Vec<Sql>) -> Result<i64, String> {
    library
        .connection
        .query_row(sql, params_from_iter(values), |row| row.get(0))
        .map_err(failed)
}

fn exists(library: &Library, sql: &str) -> Result<bool, String> {
    Ok(library
        .connection
        .query_row(sql, [], |_| Ok(()))
        .optional()
        .map_err(failed)?
        .is_some())
}

pub fn status(library: &Library) -> Reply {
    Ok(json!({
        "databasePath": library.database_path.to_string_lossy(),
        "fts5Enabled": count(library, "SELECT sqlite_compileoption_used('ENABLE_FTS5')", vec![])? == 1,
        "schemaVersion": count(library, "PRAGMA user_version", vec![])?,
        "searchIndexing": exists(library, "SELECT 1 FROM app_settings WHERE key = 'search_index_pending'")?,
        "itemCount": count(library, "SELECT COUNT(*) FROM items WHERE archived = 0", vec![])?,
    }))
}

/// What the last page's cursor says to start after: numbers and then an id, `length` in all, or
/// nothing on the first page.
pub fn read_cursor(payload: &Value, length: usize) -> Result<Vec<Sql>, String> {
    let Some(cursor) = payload["cursor"].as_str() else {
        return Ok(Vec::new());
    };
    let read = || {
        let parts = serde_json::from_str::<Vec<Value>>(cursor).ok()?;
        let (id, numbers) = parts.split_last()?;
        let mut after: Vec<Sql> = numbers
            .iter()
            .map(|value| match value.as_i64() {
                Some(whole) => Some(Sql::Integer(whole)),
                None => value.as_f64().map(Sql::Real),
            })
            .collect::<Option<_>>()?;
        after.push(Sql::Text(id.as_str()?.to_string()));
        (after.len() == length).then_some(after)
    };
    read().ok_or_else(|| {
        "invalid storage input: the page cursor is not valid; load the list from the top".into()
    })
}

/// The next page's cursor, which is the sort key of this one's last row.
pub fn next_cursor<T>(more: bool, last: Option<&T>, key: impl Fn(&T) -> Value) -> Option<String> {
    last.filter(|_| more).map(|last| key(last).to_string())
}

/// `clampLimit` in `storage/shared.ts`.
pub fn clamp_limit(limit: &Value, fallback: i64, most: i64) -> i64 {
    limit
        .as_f64()
        .map_or(fallback, |limit| (limit as i64).clamp(1, most))
}

pub fn page(library: &Library, payload: &Value, meaning: &Meaning) -> Reply {
    let archived = match payload["scope"]["_tag"].as_str() {
        Some("Active") => 0,
        Some("Archived") => 1,
        _ => {
            let id = payload["scope"]["spaceId"].as_str().unwrap_or_default();
            return crate::spaces::page(library, id, payload, meaning);
        }
    };
    let limit = payload["limit"]
        .as_i64()
        .filter(|limit| (0..i64::MAX).contains(limit))
        .ok_or("the page size is not valid")?;
    let after = read_cursor(payload, 3)?;
    let keyset = if after.is_empty() {
        ""
    } else {
        "AND (updated_at, created_at, id) < (?2, ?3, ?4)"
    };
    let sql = format!(
        "SELECT {ITEM_COLUMNS} FROM items WHERE archived = {archived} {keyset}
         ORDER BY updated_at DESC, created_at DESC, id DESC LIMIT ?1"
    );
    let mut values = vec![Sql::Integer(limit + 1)];
    values.extend(after);
    let mut cards = select(library, &sql, values)?;
    let more = cards.len() as i64 > limit;
    cards.truncate(limit as usize);
    let next = next_cursor(more, cards.last(), |last| {
        json!([last["updatedAt"], last["createdAt"], last["id"]])
    });
    let total = count(
        library,
        &format!("SELECT COUNT(*) FROM items WHERE archived = {archived}"),
        vec![],
    )?;
    Ok(json!({ "cards": cards, "next": next, "total": total }))
}

pub fn by_id(library: &Library, payload: &Value) -> Reply {
    let sql = format!(
        "SELECT {ITEM_COLUMNS} FROM items WHERE id IN (SELECT value FROM json_each(?1))
         ORDER BY updated_at DESC, created_at DESC"
    );
    let ids = Sql::Text(payload["ids"].to_string());
    Ok(Value::Array(select(library, &sql, vec![ids])?))
}

/// The columns of a card, for a query that calls `items` `i`.
pub fn qualified_columns() -> String {
    let columns: Vec<String> = ITEM_COLUMNS
        .split(',')
        .map(|column| format!("i.{}", column.trim()))
        .collect();
    columns.join(", ")
}

/// The cards of these items, in the order asked for.
pub fn in_order(library: &Library, ids: &[String]) -> Result<Vec<Value>, String> {
    let sql = format!(
        "SELECT {} FROM json_each(?1) wanted JOIN items i ON i.id = wanted.value
         ORDER BY wanted.key",
        qualified_columns()
    );
    select(library, &sql, vec![Sql::Text(json!(ids).to_string())])
}

/// The one card a write answers with.
pub fn one(library: &Library, id: &str) -> Reply {
    let sql = format!("SELECT {ITEM_COLUMNS} FROM items WHERE id = ?1");
    select(library, &sql, vec![Sql::Text(id.to_string())])?
        .pop()
        .ok_or_else(|| format!("item not found: {id}"))
}

/// `readItem` in `storage/rows.ts`: everything there is on one item.
pub fn detail(library: &Library, id: &str) -> Result<Option<Value>, String> {
    let sql = format!("SELECT {ITEM_COLUMNS}, body, body_format, note FROM items WHERE id = ?1");
    library
        .connection
        .query_row(&sql, [id], |row| {
            let text = |name: &str| row.get::<_, Option<String>>(name);
            let metadata = read_json(row.get::<_, String>("metadata")?.as_bytes())
                .ok()
                .filter(Value::is_object)
                .unwrap_or_else(|| json!({}));
            Ok(json!({
                "id": text("id")?,
                "kind": text("kind")?,
                "title": text("title")?,
                "description": text("description")?,
                "body": text("body")?.unwrap_or_default(),
                "bodyFormat": text("body_format")?.unwrap_or_else(|| "md".into()),
                "note": text("note")?.unwrap_or_default(),
                "sourceUrl": text("source_url")?,
                "sourceLabel": text("source_label")?,
                "localAssetPath": text("local_asset_path")?,
                "thumbnailPath": text("thumbnail_path")?,
                "ocrText": text("ocr_text")?,
                "palette": metadata["palette"].as_array(),
                "metadata": metadata,
                "createdAt": row.get::<_, i64>("created_at")?,
                "updatedAt": row.get::<_, i64>("updated_at")?,
                "archived": row.get::<_, i64>("archived")? != 0,
            }))
        })
        .optional()
        .map_err(failed)
}

/// The item's article HTML, taken out of its metadata; null when it has none.
fn take_html(item: &mut Value) -> Value {
    let html = item["metadata"]
        .as_object_mut()
        .and_then(|metadata| metadata.shift_remove("html"));
    html.filter(|html| html.as_str().is_some_and(|html| !trim(html).is_empty()))
        .unwrap_or(Value::Null)
}

/// The item view's record: everything but the article HTML, which only the reader asks for.
pub fn item(library: &Library, payload: &Value) -> Reply {
    let Some(mut item) = detail(library, payload["id"].as_str().unwrap_or_default())? else {
        return Ok(Value::Null);
    };
    let html = take_html(&mut item);
    item["hasArticleContent"] = json!(!html.is_null());
    Ok(item)
}

pub fn article_html(library: &Library, payload: &Value) -> Reply {
    let item = detail(library, payload["id"].as_str().unwrap_or_default())?;
    Ok(item.map_or(Value::Null, |mut item| take_html(&mut item)))
}

pub fn content(library: &Library, payload: &Value) -> Reply {
    let id = payload["id"].as_str().unwrap_or_default();
    library
        .connection
        .query_row(
            "SELECT id, body, body_format FROM items WHERE id = ?1",
            [id],
            |row| {
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "body": row.get::<_, String>(1)?,
                    "bodyFormat": row.get::<_, String>(2)?,
                }))
            },
        )
        .optional()
        .map_err(failed)?
        .ok_or_else(|| format!("item not found: {id}"))
}

pub fn space(row: &Row) -> rusqlite::Result<Value> {
    let kind: String = row.get("kind")?;
    let query: Value = read_json(row.get::<_, String>("query")?.as_bytes()).unwrap_or(Value::Null);
    let mut space = json!({
        "id": row.get::<_, String>("id")?,
        "name": row.get::<_, String>("name")?,
        "color": row.get::<_, String>("color")?,
        "query": pick(&query, &["text", "kind"]),
        "kind": kind,
        "position": row.get::<_, f64>("position")?,
        "createdAt": row.get::<_, i64>("created_at")?,
        "updatedAt": row.get::<_, i64>("updated_at")?,
    });
    if kind == "regular" {
        if let Some(count) = row.get::<_, Option<i64>>("item_count")? {
            space["itemCount"] = json!(count);
        }
    }
    Ok(space)
}

pub fn spaces(library: &Library) -> Reply {
    let mut statement = library
        .connection
        .prepare_cached(
            "SELECT spaces.*, COALESCE(membership.item_count, 0) AS item_count FROM spaces
             LEFT JOIN (
               SELECT s.space_id, COUNT(*) AS item_count FROM space_items s
               JOIN items i ON i.id = s.item_id WHERE i.archived = 0 GROUP BY s.space_id
             ) membership ON membership.space_id = spaces.id
             ORDER BY spaces.position, spaces.created_at",
        )
        .map_err(failed)?;
    let rows = statement.query_map([], space).map_err(failed)?;
    let spaces = rows.collect::<rusqlite::Result<Vec<_>>>().map_err(failed)?;
    Ok(Value::Array(spaces))
}

pub fn sample_count(library: &Library) -> Reply {
    let sql = format!("SELECT COUNT(*) FROM items WHERE {IS_SAMPLE}");
    Ok(json!(count(library, &sql, vec![])?))
}

pub fn onboarding_completed(library: &Library) -> Reply {
    Ok(json!(exists(
        library,
        "SELECT 1 FROM app_settings WHERE key = 'onboarding_completed'"
    )?))
}
