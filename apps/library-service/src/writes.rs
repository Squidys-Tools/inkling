//! The library's writes to items, as `packages/library/src/storage/items.ts` makes them, and
//! what `library-server.ts` tells the windows after each.

use crate::cards::{self, failed, Reply, IS_SAMPLE};
use crate::database::Library;
use crate::text::{http_url, markdown_to_plain_text, non_empty, trim, url_key};
use rusqlite::{params, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}

fn new_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

fn invalid(detail: &str) -> String {
    format!("invalid storage input: {detail}")
}

fn not_found(id: &str) -> String {
    format!("item not found: {id}")
}

fn text<'a>(input: &'a Value, name: &str) -> Option<&'a str> {
    input[name].as_str()
}

fn begin(library: &Library) -> Result<Transaction<'_>, String> {
    Transaction::new_unchecked(&library.connection, TransactionBehavior::Immediate).map_err(failed)
}

fn source_url(value: &str) -> Result<url::Url, String> {
    http_url(value).ok_or_else(|| invalid("sourceUrl must use HTTP or HTTPS and include a host"))
}

/// The hash a repeated note or quote is found by.
fn fingerprint(identity: &Value) -> String {
    Sha256::digest(identity.to_string())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The metadata with the sample mark set as `sample` says, whatever it claims itself.
fn mark_sample(metadata: Option<&Value>, sample: bool) -> Map<String, Value> {
    let mut marked = metadata
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    // Keeps the other keys in their order, which is stored.
    marked.shift_remove("sample");
    if sample {
        marked.insert("sample".into(), json!(true));
    }
    marked
}

/// A sample the user saves again, or writes in, is theirs from then on.
fn adopt(library: &Library, id: &str) -> Result<(), String> {
    library
        .connection
        .execute(
            &format!(
                "UPDATE items SET metadata = json_remove(metadata, '$.sample')
                 WHERE id = ?1 AND {IS_SAMPLE}"
            ),
            [id],
        )
        .map_err(failed)?;
    Ok(())
}

/// Queues a job unless one like it is waiting or running. Says whether it queued one, which
/// the caller announces once its transaction has committed.
fn enqueue(library: &Library, item_id: &str, kind: &str) -> Result<bool, String> {
    let database = &library.connection;
    let waiting = database
        .query_row(
            "SELECT 1 FROM jobs WHERE item_id = ?1 AND kind = ?2
             AND status IN ('pending', 'processing') LIMIT 1",
            [item_id, kind],
            |_| Ok(()),
        )
        .optional()
        .map_err(failed)?;
    if waiting.is_some() {
        return Ok(false);
    }
    database
        .execute(
            "INSERT INTO jobs (id, item_id, kind, status, created_at)
             VALUES (?1, ?2, ?3, 'pending', ?4)",
            params![new_id()?, item_id, kind, now()],
        )
        .map_err(failed)?;
    database
        .execute(
            "INSERT INTO app_settings (key, value) VALUES ('job_queue_revision', '1')
             ON CONFLICT(key) DO UPDATE SET value = CAST(app_settings.value AS INTEGER) + 1",
            [],
        )
        .map_err(failed)?;
    Ok(true)
}

fn items_changed(library: &Library, ids: &[&str]) {
    library.publish(json!({ "_tag": "ItemsChanged", "ids": ids }));
}

fn spaces_changed(library: &Library) {
    library.publish(json!({ "_tag": "SpacesChanged" }));
}

fn jobs_changed(library: &Library, id: &str) {
    library.publish(json!({ "_tag": "JobsChanged", "itemIds": [id] }));
}

/// How a capture finds the item it repeats: a column and the value it holds.
struct Identity<'a> {
    column: &'static str,
    value: &'a str,
    /// Saving a sample again as one's own makes it one's own.
    adopts: bool,
}

/// Answers with the item already saved, restored if it was archived, or adds a new one.
fn capture(
    library: &Library,
    identity: Identity,
    job: &str,
    insert: impl FnOnce(&str, i64) -> rusqlite::Result<usize>,
) -> Reply {
    let at = now();
    let transaction = begin(library)?;
    let found: Option<String> = transaction
        .query_row(
            &format!(
                "SELECT id FROM items WHERE {} = ?1 ORDER BY archived, created_at LIMIT 1",
                identity.column
            ),
            [identity.value],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?;
    let existing = found.is_some();
    let (id, changed) = match found {
        Some(id) => {
            if identity.adopts {
                adopt(library, &id)?;
            }
            let restored = transaction
                .execute(
                    "UPDATE items SET archived = 0, updated_at = ?1 WHERE id = ?2 AND archived = 1",
                    params![at, id],
                )
                .map_err(failed)?;
            (id, restored > 0)
        }
        None => {
            let id = new_id()?;
            insert(&id, at).map_err(failed)?;
            enqueue(library, &id, job)?;
            (id, true)
        }
    };
    let mut item = cards::detail(library, &id)?.ok_or_else(|| not_found(&id))?;
    transaction.commit().map_err(failed)?;
    if !existing {
        jobs_changed(library, &id);
    }
    if changed {
        items_changed(library, &[&id]);
        if existing {
            spaces_changed(library);
        }
    }
    item["existing"] = json!(existing);
    Ok(item)
}

pub fn create_note(library: &Library, input: &Value) -> Reply {
    // A note's exact body is its identity: the space around it belongs to it.
    let body = text(input, "body").unwrap_or_default();
    if trim(body).is_empty() {
        return Err(invalid("note body cannot be empty"));
    }
    let sample = input["sample"] == true;
    let hash = fingerprint(&json!(["note", body]));
    let metadata = Value::Object(mark_sample(input.get("metadata"), sample)).to_string();
    let identity = Identity {
        column: "content_fingerprint",
        value: &hash,
        adopts: !sample,
    };
    capture(library, identity, "generate_embedding", |id, at| {
        library.connection.execute(
            "INSERT INTO items (id, kind, title, description, body, body_format, metadata,
             ocr_text, content_fingerprint, created_at, updated_at)
             VALUES (?1, 'note', ?2, ?3, ?4, 'md', ?5, '', ?6, ?7, ?7)",
            params![
                id,
                non_empty(text(input, "title")),
                markdown_to_plain_text(body),
                body,
                metadata,
                hash,
                at
            ],
        )
    })
}

pub fn create_quote(library: &Library, input: &Value) -> Reply {
    let body = trim(text(input, "body").unwrap_or_default());
    if body.is_empty() {
        return Err(invalid("quote text cannot be empty"));
    }
    if body.encode_utf16().count() > 2000 {
        return Err(invalid("quote text must be at most 2000 characters"));
    }
    let attribution = non_empty(text(input, "attribution"));
    if attribution.is_some_and(|by| by.encode_utf16().count() > 240) {
        return Err(invalid("quote attribution must be at most 240 characters"));
    }
    let url = non_empty(text(input, "sourceUrl"))
        .map(source_url)
        .transpose()?;
    let label = match &url {
        Some(url) => url.host_str(),
        None => non_empty(attribution.and_then(|by| by.split(',').next())),
    };
    let sample = input["sample"] == true;
    let mut metadata = mark_sample(input.get("metadata"), sample);
    metadata.insert("quoteText".into(), json!(body));
    if let Some(by) = attribution {
        metadata.insert("attribution".into(), json!(by));
    }
    let url_text = url.as_ref().map(url::Url::as_str);
    if let Some(url) = url_text {
        metadata.insert("sourceUrl".into(), json!(url));
    }
    let whole = match attribution {
        Some(by) => format!("{body}\n\n{by}"),
        None => body.to_string(),
    };
    metadata.insert("text".into(), json!(whole));
    let metadata = Value::Object(metadata).to_string();
    let hash = fingerprint(&json!(["quote", body, url_text]));
    let identity = Identity {
        column: "content_fingerprint",
        value: &hash,
        adopts: !sample,
    };
    capture(library, identity, "generate_embedding", |id, at| {
        library.connection.execute(
            "INSERT INTO items (id, kind, title, description, body, body_format, source_url,
             source_label, metadata, ocr_text, content_fingerprint, created_at, updated_at)
             VALUES (?1, 'quote', ?2, ?3, '', '', ?4, ?5, ?6, '', ?7, ?8, ?8)",
            params![id, body, attribution, url_text, label, metadata, hash, at],
        )
    })
}

pub fn capture_url(library: &Library, input: &Value) -> Reply {
    let url = source_url(text(input, "sourceUrl").unwrap_or_default())?;
    let label = url.host_str().unwrap_or_default();
    let given = non_empty(text(input, "title"));
    let title = given.unwrap_or(label);
    let metadata = json!({
        "captureSource": text(input, "captureSource").unwrap_or_default(),
        "pendingUrlCapture": { "initialTitle": title, "preserveTitle": given.is_some() },
        "sourceUrl": url.as_str(),
        "text": "",
        "imageUrls": [],
        "imageDimensions": [],
        "safeEmbeds": [],
        "html": "",
    })
    .to_string();
    let key = url_key(&url);
    let identity = Identity {
        column: "url_key",
        value: &key,
        adopts: false,
    };
    capture(library, identity, "enrich_url", |id, at| {
        library.connection.execute(
            "INSERT INTO items (id, kind, title, description, body, body_format, source_url,
             source_label, metadata, ocr_text, url_key, created_at, updated_at)
             VALUES (?1, 'url', ?2, NULL, '', '', ?3, ?4, ?5, '', ?6, ?7, ?7)",
            params![id, title, url.as_str(), label, metadata, key, at],
        )
    })
}

pub fn update_item(library: &Library, input: &Value) -> Reply {
    let id = text(input, "id").unwrap_or_default();
    let body = text(input, "body");
    if body.is_some_and(|body| trim(body).is_empty()) {
        return Err(invalid("body cannot be empty"));
    }
    let given = |name: &str| !input[name].is_null();
    let transaction = begin(library)?;
    let current = cards::detail(library, id)?.ok_or_else(|| not_found(id))?;
    let is_note = current["kind"] == "note";
    // A note's words are its body; a second, unseen note on it would still be found by search.
    if given("note") && is_note {
        return Err(invalid("a note keeps its words in its body"));
    }
    let metadata = (given("metadata") || given("metadataPatch")).then(|| {
        let mut merged = if given("metadata") {
            input["metadata"].clone()
        } else {
            current["metadata"].clone()
        };
        if !given("metadata") {
            if let (Some(merged), Some(patch)) =
                (merged.as_object_mut(), input["metadataPatch"].as_object())
            {
                merged.extend(patch.clone());
            }
        }
        // Only capture marks a sample, so a metadata write keeps the mark as it was.
        Value::Object(mark_sample(
            Some(&merged),
            current["metadata"]["sample"] == true,
        ))
    });
    // A note's identity is its exact markdown; other bodies are trimmed.
    let body = body.map(|body| if is_note { body } else { trim(body) });
    let mut hash = body
        .filter(|_| is_note)
        .map(|body| fingerprint(&json!(["note", body])));
    let url = text(input, "sourceUrl").map(source_url).transpose()?;
    if let (Some(url), true) = (&url, current["kind"] == "quote") {
        let quote = metadata.as_ref().unwrap_or(&current["metadata"])["quoteText"]
            .as_str()
            .or(current["title"].as_str())
            .or(current["body"].as_str())
            .unwrap_or_default();
        hash = Some(fingerprint(&json!(["quote", trim(quote), url.as_str()])));
    }
    if let Some(format) = text(input, "bodyFormat") {
        let format = trim(format).to_lowercase();
        if !format.is_empty() && format != "md" {
            return Err(invalid("bodyFormat must be 'md'"));
        }
    }
    let format = (body.is_some() || given("bodyFormat")).then_some("md");
    let description = match text(input, "description") {
        Some(description) => Some(trim(description).to_string()),
        None => body.map(markdown_to_plain_text),
    };
    transaction
        .execute(
            "UPDATE items SET title = COALESCE(?1, title), description = COALESCE(?2, description),
             body = COALESCE(?3, body), body_format = COALESCE(?4, body_format),
             note = COALESCE(?5, note), source_url = COALESCE(?6, source_url),
             source_label = COALESCE(?7, source_label),
             local_asset_path = COALESCE(?8, local_asset_path),
             thumbnail_path = COALESCE(?9, thumbnail_path), metadata = COALESCE(?10, metadata),
             content_fingerprint = COALESCE(?11, content_fingerprint), updated_at = ?12
             WHERE id = ?13",
            params![
                text(input, "title").map(trim),
                description,
                body,
                format,
                text(input, "note"),
                url.as_ref().map(url::Url::as_str),
                text(input, "sourceLabel"),
                text(input, "localAssetPath"),
                text(input, "thumbnailPath"),
                metadata.map(|metadata| metadata.to_string()),
                hash,
                now(),
                id
            ],
        )
        .map_err(failed)?;
    if ["title", "description", "body"].into_iter().any(given) {
        adopt(library, id)?;
    }
    let searched = [
        "title",
        "description",
        "body",
        "bodyFormat",
        "note",
        "metadata",
        "metadataPatch",
        "localAssetPath",
    ];
    let queued = searched.into_iter().any(given) && enqueue(library, id, "generate_embedding")?;
    let card = cards::one(library, id)?;
    transaction.commit().map_err(failed)?;
    if queued {
        jobs_changed(library, id);
    }
    items_changed(library, &[id]);
    Ok(card)
}

pub fn set_archived(library: &Library, input: &Value) -> Reply {
    let id = text(input, "id").unwrap_or_default();
    let updated = library
        .connection
        .execute(
            "UPDATE items SET archived = ?1, updated_at = ?2 WHERE id = ?3",
            params![input["archived"] == true, now(), id],
        )
        .map_err(failed)?;
    if updated == 0 {
        return Err(not_found(id));
    }
    let card = cards::one(library, id)?;
    items_changed(library, &[id]);
    spaces_changed(library);
    Ok(card)
}

/// One statement, so all of them move or none do. The answer is the cards it moved, which is
/// what an undo moves back.
pub fn set_archived_many(library: &Library, input: &Value) -> Reply {
    let archived = input["archived"] == true;
    let moved: Vec<String> = library
        .connection
        .prepare_cached(
            "UPDATE items SET archived = ?1, updated_at = ?2
             WHERE id IN (SELECT value FROM json_each(?3)) AND archived <> ?1 RETURNING id",
        )
        .and_then(|mut statement| {
            statement
                .query_map(params![archived, now(), input["ids"].to_string()], |row| {
                    row.get(0)
                })?
                .collect()
        })
        .map_err(failed)?;
    let cards = cards::by_id(library, &json!({ "ids": moved }))?;
    let ids: Vec<&str> = cards
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|card| card["id"].as_str())
        .collect();
    if !ids.is_empty() {
        items_changed(library, &ids);
        spaces_changed(library);
    }
    Ok(cards)
}

/// Deleting is only for what the user archived and for samples.
const ARCHIVED: &str = "archived = 1";

fn is_safe_item_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// `which` is checked again as the row is deleted, so an item that changed since it was listed
/// stays. The files step aside first, and come back if the row does.
fn remove(library: &Library, id: &str, which: &str) -> Result<(), String> {
    let database = &library.connection;
    let listed = database
        .query_row(
            &format!("SELECT 1 FROM items WHERE id = ?1 AND {which}"),
            [id],
            |_| Ok(()),
        )
        .optional()
        .map_err(failed)?;
    if listed.is_none() {
        return Err(not_found(id));
    }
    let mut aside = None;
    if is_safe_item_id(id) {
        let folder = library
            .database_path
            .parent()
            .unwrap_or(Path::new(""))
            .join("assets")
            .join("items");
        let from = folder.join(id);
        let to = folder.join(format!("{id}.delete-{}", new_id()?));
        match std::fs::rename(&from, &to) {
            Ok(()) => aside = Some((from, to)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    let delete = || {
        let transaction = begin(library)?;
        let deleted = transaction
            .execute(
                &format!("DELETE FROM items WHERE id = ?1 AND {which}"),
                [id],
            )
            .map_err(failed)?;
        if deleted == 0 {
            return Err(not_found(id));
        }
        for table in ["space_items", "space_exclusions", "item_image_fingerprints"] {
            transaction
                .execute(&format!("DELETE FROM {table} WHERE item_id = ?1"), [id])
                .map_err(failed)?;
        }
        transaction.commit().map_err(failed)
    };
    let deleted = delete();
    if let Some((from, to)) = aside {
        if deleted.is_err() {
            let _ = std::fs::rename(to, from);
        } else {
            std::fs::remove_dir_all(to).map_err(|error| error.to_string())?;
        }
    }
    deleted
}

pub fn delete_item(library: &Library, input: &Value) -> Reply {
    let id = text(input, "id").unwrap_or_default();
    remove(library, id, ARCHIVED)?;
    library.publish(json!({ "_tag": "ItemsRemoved", "ids": [id] }));
    spaces_changed(library);
    Ok(Value::Null)
}

/// An item that fails, or changed after the list was read, is kept.
fn remove_all(library: &Library, which: &str) -> Reply {
    let listed: Vec<String> = library
        .connection
        .prepare(&format!("SELECT id FROM items WHERE {which}"))
        .and_then(|mut statement| statement.query_map([], |row| row.get(0))?.collect())
        .map_err(failed)?;
    let removed: Vec<String> = listed
        .into_iter()
        .filter(|id| remove(library, id, which).is_ok())
        .collect();
    library.publish(json!({ "_tag": "ItemsRemoved", "ids": removed }));
    spaces_changed(library);
    Ok(json!(removed))
}

pub fn delete_archived(library: &Library) -> Reply {
    remove_all(library, ARCHIVED)
}

pub fn remove_samples(library: &Library) -> Reply {
    remove_all(library, IS_SAMPLE)
}

pub fn complete_onboarding(library: &Library) -> Reply {
    library
        .connection
        .execute(
            "INSERT OR REPLACE INTO app_settings (key, value) VALUES ('onboarding_completed', '1')",
            [],
        )
        .map_err(failed)?;
    Ok(Value::Null)
}
