//! Links from another app, as `packages/library/src/storage/import-links.ts` saves them: each
//! is a card at once, and the ordinary jobs read its page.

use crate::cards::{failed, strings, utf16_prefix, Reply};
use crate::database::Library;
use crate::export::setting;
use crate::jobs::{enqueue, jobs_changed};
use crate::text::{http_url, non_empty, url_key};
use crate::writes::{begin, new_id, now, remove, spaces_changed, text, ARCHIVED};
use rusqlite::params;
use serde_json::{json, Value};
use std::collections::HashSet;

/// Small enough that a capture made during a long import waits for one batch, not the import.
const BATCH: usize = 250;
const MOST_LABELS: usize = 30;
const LAST: &str = "last_link_import";

struct Link {
    key: String,
    url: url::Url,
    title: Option<String>,
    saved_at: Option<i64>,
    about: Vec<(&'static str, Value)>,
}

fn cut(value: Option<&str>, length: usize) -> Option<&str> {
    non_empty(value).map(|value| utf16_prefix(value, length))
}

fn labels(values: &Value) -> Vec<&str> {
    let values = values.as_array().map_or(&[][..], Vec::as_slice);
    values
        .iter()
        .filter_map(|value| cut(value.as_str(), 100))
        .take(MOST_LABELS)
        .collect()
}

fn read(link: &Value, at: i64) -> Option<Link> {
    let url = http_url(text(link, "url")?)?;
    let mut about = Vec::new();
    for name in ["tags", "folder"] {
        let labels = labels(&link[name]);
        if !labels.is_empty() {
            about.push((name, json!(labels)));
        }
    }
    if let Some(note) = cut(text(link, "note"), 10_000) {
        about.push(("note", json!(note)));
    }
    Some(Link {
        key: url_key(&url),
        title: cut(text(link, "title"), 1_000).map(String::from),
        saved_at: link["savedAt"]
            .as_f64()
            .filter(|saved| *saved > 0.0 && *saved <= at as f64)
            .map(|saved| saved as i64),
        url,
        about,
    })
}

fn held(library: &Library, links: &[Link]) -> Result<HashSet<String>, String> {
    let keys: Vec<&str> = links.iter().map(|link| link.key.as_str()).collect();
    let sql = "SELECT url_key FROM items WHERE url_key IN (SELECT value FROM json_each(?1))";
    Ok(strings(library, sql, [json!(keys).to_string()])?
        .into_iter()
        .collect())
}

fn save(
    library: &Library,
    link: &Link,
    from: &str,
    batch: &str,
    at: i64,
) -> Result<String, String> {
    let id = new_id()?;
    let label = link.url.host_str().unwrap_or_default();
    let title = link.title.as_deref().unwrap_or(label);
    let mut metadata = json!({
        "captureSource": "import",
        // A title from the other app is the user's, and stays; a missing one is filled in.
        "pendingUrlCapture": { "initialTitle": title, "preserveTitle": link.title.is_some() },
        "sourceUrl": link.url.as_str(),
        "text": "",
        "imageUrls": [],
        "imageDimensions": [],
        "safeEmbeds": [],
        "html": "",
        "imported": { "from": from, "batch": batch, "at": at },
    });
    for (name, value) in &link.about {
        metadata["imported"][name] = value.clone();
    }
    // Saved when the user saved it there; it arrives now, so the import shows at the top.
    library
        .connection
        .execute(
            "INSERT INTO items (id, kind, title, description, body, body_format, source_url,
             source_label, metadata, ocr_text, url_key, created_at, updated_at)
             VALUES (?1, 'url', ?2, NULL, '', '', ?3, ?4, ?5, '', ?6, ?7, ?8)",
            params![
                id,
                title,
                link.url.as_str(),
                label,
                metadata.to_string(),
                link.key,
                link.saved_at.unwrap_or(at),
                at
            ],
        )
        .map_err(failed)?;
    enqueue(library, &id, "enrich_url")?;
    Ok(id)
}

pub async fn import(library: &Library, input: &Value) -> Reply {
    let at = now();
    let from = cut(text(input, "from"), 60).unwrap_or("another app");
    let given = input["links"].as_array().map_or(&[][..], Vec::as_slice);
    let (mut rejected, mut existing, mut added) = (0, 0, 0);
    let mut seen = HashSet::new();
    let mut links = Vec::new();
    for link in given {
        match read(link, at) {
            None => rejected += 1,
            Some(link) if !seen.insert(link.key.clone()) => existing += 1,
            Some(link) => links.push(link),
        }
    }
    let report = |batch: Option<&str>, added: usize, existing: usize| json!({ "batch": batch, "added": added, "existing": existing, "rejected": rejected });
    if input["dryRun"] == true {
        for links in links.chunks(BATCH) {
            let held = held(library, links)?.len();
            existing += held;
            added += links.len() - held;
        }
        return Ok(report(None, added, existing));
    }
    let batch = new_id()?;
    for links in links.chunks(BATCH) {
        let transaction = begin(library)?;
        // Each batch looks again, so a page captured while the import runs is not saved twice.
        let held = held(library, links)?;
        let mut saved = Vec::new();
        for link in links.iter().filter(|link| !held.contains(&link.key)) {
            saved.push(save(library, link, from, &batch, at)?);
        }
        transaction.commit().map_err(failed)?;
        existing += held.len();
        added += saved.len();
        for id in saved {
            jobs_changed(library, &id);
        }
        tokio::task::yield_now().await;
    }
    if added == 0 {
        return Ok(report(None, added, existing));
    }
    library
        .connection
        .execute(
            "INSERT OR REPLACE INTO app_settings (key, value) VALUES (?1, ?2)",
            [
                LAST,
                &json!({ "batch": batch, "from": from, "at": at }).to_string(),
            ],
        )
        .map_err(failed)?;
    library.publish(json!({ "_tag": "LibraryReplaced" }));
    Ok(report(Some(&batch), added, existing))
}

const IN_BATCH: &str = "json_valid(metadata) AND json_extract(metadata, '$.imported.batch') = ?1";
/// Not the user's since: renamed, archived or written in, each of which moves `updated_at` past
/// the import's own time as reading the page does not, or filed in a Space.
const UNTOUCHED: &str = "json_valid(metadata) AND json_extract(metadata, '$.imported.batch') = ?1
  AND archived = 0 AND updated_at <= json_extract(metadata, '$.imported.at')
  AND NOT EXISTS (SELECT 1 FROM space_items WHERE item_id = items.id)";

fn count(library: &Library, which: &str, batch: &str) -> Result<usize, String> {
    let sql = format!("SELECT COUNT(*) FROM items WHERE {which}");
    library
        .connection
        .query_row(&sql, [batch], |row| row.get::<_, u32>(0))
        .map(|count| count as usize)
        .map_err(failed)
}

pub fn last(library: &Library) -> Reply {
    let last = setting(library, LAST)?;
    let (Some(batch), Some(from), true) = (
        text(&last, "batch"),
        text(&last, "from"),
        last["at"].is_number(),
    ) else {
        return Ok(Value::Null);
    };
    let untouched = count(library, UNTOUCHED, batch)?;
    if untouched == 0 {
        return Ok(Value::Null);
    }
    let kept = count(library, IN_BATCH, batch)? - untouched;
    Ok(json!({
        "batch": batch, "from": from, "importedAt": last["at"], "count": untouched, "kept": kept,
    }))
}

pub fn undo(library: &Library, input: &Value) -> Reply {
    let batch = text(input, "batch").unwrap_or_default();
    // Choosing and archiving them is one statement, so an edit made meanwhile lands before it
    // and keeps its item, or after and finds it archived.
    let sql =
        format!("UPDATE items SET archived = 1, updated_at = ?2 WHERE {UNTOUCHED} RETURNING id");
    let ids = strings(library, &sql, params![batch, now()])?;
    let chosen = ids.len();
    let removed: Vec<String> = ids
        .into_iter()
        .filter(|id| remove(library, id, ARCHIVED).is_ok())
        .collect();
    // A delete that failed left its item archived: it is neither removed nor the user's.
    let kept = count(library, IN_BATCH, batch)? - (chosen - removed.len());
    library
        .connection
        .execute(
            "DELETE FROM app_settings WHERE key = ?1 AND json_valid(value)
             AND json_extract(value, '$.batch') = ?2",
            [LAST, batch],
        )
        .map_err(failed)?;
    library.publish(json!({ "_tag": "ItemsRemoved", "ids": removed }));
    spaces_changed(library);
    Ok(json!({ "removed": removed, "kept": kept }))
}
