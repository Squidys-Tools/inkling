//! Makes a library's tables and brings an older library's to this schema, as
//! `packages/library/src/storage/schema.ts` does. An update is one transaction: it happens whole,
//! or the library is as it was.

use crate::cards::IS_SAMPLE;
use crate::files::screenshot_title;
use crate::index::{words, PENDING};
use crate::log;
use crate::text::{http_url, read_json, trim, url_key};
use crate::writes::fingerprint;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::json;

/// `SCHEMA_VERSION` in `packages/library/src/storage/schema-version.ts`.
pub const VERSION: i64 = 15;

const TABLES: &str = include_str!("schema.sql");

/// What JavaScript's `trim` takes off.
const SPACES: &str = "\t\n\u{b}\u{c}\r \u{a0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";

const SCREENSHOT_HASH: &str =
    "CASE WHEN json_valid(metadata) THEN json_extract(metadata, '$.screenshotHash') END";

fn failed(error: rusqlite::Error) -> String {
    format!("the library could not be opened: {error}")
}

/// The schema a library has, 0 for a new one. A newer inkling's is refused: bringing it down to
/// this one would lose data.
pub fn version(connection: &Connection) -> Result<i64, String> {
    let version = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(failed)?;
    if version > VERSION {
        return Err("This library was saved by a newer version of inkling and is unchanged. Update inkling to open it.".into());
    }
    Ok(version)
}

pub fn prepare(connection: &mut Connection) -> Result<(), String> {
    let from = version(connection)?;
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(failed)?;
    if from < VERSION {
        update(&transaction, from).map_err(failed)?;
        return transaction.commit().map_err(failed);
    }
    // Neither is worth a library that does not open.
    match mend(&transaction) {
        Ok(()) => transaction.commit().map_err(failed)?,
        Err(error) => log::failed(
            "the library could not be tidied",
            error.to_string().as_str(),
        ),
    }
    Ok(())
}

fn update(db: &Transaction, from: i64) -> rusqlite::Result<()> {
    // First, so the updates below do not each fire an old trigger that reads the whole library.
    drop_index(db)?;
    if from > 0 {
        ensure(db, "items", "ocr_text", "TEXT NOT NULL DEFAULT ''")?;
    }
    db.execute_batch(TABLES)?;
    for (table, column, definition) in [
        ("jobs", "worker_id", "TEXT"),
        ("jobs", "lease_until", "INTEGER"),
        ("jobs", "progress_current", "INTEGER NOT NULL DEFAULT 0"),
        ("jobs", "progress_total", "INTEGER"),
        ("jobs", "progress_message", "TEXT"),
        ("items", "body", "TEXT NOT NULL DEFAULT ''"),
        ("items", "body_format", "TEXT NOT NULL DEFAULT 'md'"),
        ("items", "note", "TEXT NOT NULL DEFAULT ''"),
        ("items", "url_key", "TEXT"),
        ("items", "content_hash", "TEXT"),
        ("items", "content_fingerprint", "TEXT"),
        ("spaces", "kind", "TEXT NOT NULL DEFAULT 'smart'"),
    ] {
        ensure(db, table, column, definition)?;
    }
    for (column, index) in [
        ("url_key", "idx_items_url_key"),
        ("content_hash", "idx_items_content_hash"),
        ("content_fingerprint", "idx_items_content_fingerprint"),
    ] {
        db.execute_batch(&format!(
            "CREATE INDEX IF NOT EXISTS {index} ON items ({column}) WHERE {column} IS NOT NULL"
        ))?;
    }
    db.execute_batch(&format!(
        "CREATE INDEX IF NOT EXISTS idx_items_screenshot_hash ON items ({SCREENSHOT_HASH});
         CREATE INDEX IF NOT EXISTS idx_items_sample ON items (id) WHERE {IS_SAMPLE};"
    ))?;
    fill_bodies(db)?;
    if from < 12 {
        remove_tags(db)?;
    }
    if from < 13 {
        key_pages(db)?;
    }
    if from < 14 {
        key_texts(db)?;
    }
    make_index(db)?;
    tidy_screenshots(db)?;
    db.pragma_update(None, "user_version", VERSION)
}

/// What an earlier build may have left in a library that already has this schema.
fn mend(db: &Transaction) -> rusqlite::Result<()> {
    if !is_index_whole(db)? {
        drop_index(db)?;
        make_index(db)?;
    }
    tidy_screenshots(db)
}

fn exists(db: &Connection, sql: &str) -> rusqlite::Result<bool> {
    let found = db.query_row(sql, [], |_| Ok(())).optional()?;
    Ok(found.is_some())
}

fn ensure(db: &Connection, table: &str, column: &str, definition: &str) -> rusqlite::Result<()> {
    if exists(
        db,
        &format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name = '{column}'"),
    )? {
        return Ok(());
    }
    db.execute_batch(&format!(
        "ALTER TABLE {table} ADD COLUMN {column} {definition}"
    ))
}

/// A note's words were its description once. Only rows that change are written, as each holds its
/// full metadata.
fn fill_bodies(db: &Connection) -> rusqlite::Result<()> {
    const BODY: &str = "CASE kind WHEN 'note' THEN COALESCE(description, '') ELSE '' END";
    db.execute(
        &format!(
            "UPDATE items SET body = {BODY}
             WHERE (body IS NULL OR trim(body, ?1) = '') AND body IS NOT {BODY}"
        ),
        [SPACES],
    )?;
    db.execute(
        "UPDATE items SET body_format = 'md'
         WHERE body_format IS NULL OR trim(body_format, ?1) = ''",
        [SPACES],
    )?;
    Ok(())
}

/// Version 12 removed tags.
fn remove_tags(db: &Connection) -> rusqlite::Result<()> {
    for (table, column, path) in [
        ("spaces", "query", "$.tag"),
        ("items", "metadata", "$.tags"),
    ] {
        db.execute_batch(&format!(
            "UPDATE {table} SET {column} = json_remove({column}, '{path}')
             WHERE CASE WHEN json_valid({column})
               THEN json_type({column}, '{path}') IS NOT NULL ELSE 0 END"
        ))?;
    }
    Ok(())
}

/// Version 13 keys captures to find the item a new one repeats. Files saved before it have no
/// hash to compare and never match; a page's key comes from the URL it already holds.
fn key_pages(db: &Connection) -> rusqlite::Result<()> {
    let mut pages = db.prepare(
        "SELECT rowid, source_url FROM items
         WHERE source_url IS NOT NULL AND url_key IS NULL AND kind NOT IN ('note', 'quote')",
    )?;
    let pages = pages
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(i64, String)>>>()?;
    let mut update = db.prepare("UPDATE items SET url_key = ?1 WHERE rowid = ?2")?;
    for (row, source_url) in pages {
        if let Some(url) = http_url(&source_url) {
            update.execute(params![url_key(&url), row])?;
        }
    }
    Ok(())
}

/// Version 14 keys notes and quotes by the content they hold. Rows already duplicated stay
/// duplicated; the key only lets the next identical save find the first one again.
fn key_texts(db: &Connection) -> rusqlite::Result<()> {
    let mut rows = db.prepare(
        "SELECT rowid FROM items WHERE kind IN ('note', 'quote') AND content_fingerprint IS NULL",
    )?;
    let rows = rows
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    let mut read =
        db.prepare("SELECT kind, title, body, source_url, metadata FROM items WHERE rowid = ?1")?;
    let mut update = db.prepare("UPDATE items SET content_fingerprint = ?1 WHERE rowid = ?2")?;
    for row in rows {
        let identity = read.query_row([row], |item| {
            let kind: String = item.get(0)?;
            let body: Option<String> = item.get(2)?;
            if kind == "note" {
                return Ok(Some(json!(["note", body.unwrap_or_default()])));
            }
            let metadata: String = item.get(4)?;
            let metadata = read_json(metadata.as_bytes()).unwrap_or_default();
            let title: Option<String> = item.get(1)?;
            let quote = metadata["quoteText"].as_str().map(String::from);
            let quote = quote.or(title).or(body).unwrap_or_default();
            let source: Option<String> = item.get(3)?;
            let source = source.filter(|source| !source.is_empty());
            let url = source.as_deref().and_then(http_url);
            if source.is_some() && url.is_none() {
                return Ok(None);
            }
            let url = url.as_ref().map(url::Url::as_str);
            Ok(Some(json!(["quote", trim(&quote), url])))
        })?;
        if let Some(identity) = identity {
            update.execute(params![fingerprint(&identity), row])?;
        }
    }
    Ok(())
}

fn drop_index(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch(
        "DROP TRIGGER IF EXISTS items_fts_after_insert;
         DROP TRIGGER IF EXISTS items_fts_after_update;
         DROP TRIGGER IF EXISTS items_fts_after_delete;
         DROP TABLE IF EXISTS items_fts;",
    )
}

/// Whether every item is in the search index, or will be once it is built.
fn is_index_whole(db: &Connection) -> rusqlite::Result<bool> {
    if !exists(
        db,
        "SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'items_fts'",
    )? {
        return Ok(false);
    }
    if exists(
        db,
        &format!("SELECT 1 FROM app_settings WHERE key = '{PENDING}'"),
    )? {
        return Ok(true);
    }
    // The index keeps one small size row per indexed item; counting those reads a few pages where
    // counting the index itself reads every item's text, on every launch.
    db.query_row(
        "SELECT (SELECT COUNT(*) FROM items) = (SELECT COUNT(*) FROM items_fts_docsize)",
        [],
        |row| row.get(0),
    )
}

/// An empty index, and what keeps it. `index::build` fills it.
fn make_index(db: &Connection) -> rusqlite::Result<()> {
    let row = format!(
        "INSERT INTO items_fts(rowid, item_id, title, description, source_label, ocr_text, metadata, body, note)
        VALUES (new.rowid, new.id, new.title, new.description, new.source_label, new.ocr_text, {}, new.body, new.note);",
        words("new.metadata")
    );
    // An index row shares its item's rowid: item_id is UNINDEXED, so finding a row by it reads
    // every item's text. items has no INTEGER PRIMARY KEY, so a plain VACUUM of the live library
    // could renumber its rowids and would have to rebuild this index.
    db.execute_batch(&format!(
        "CREATE VIRTUAL TABLE items_fts USING fts5(
        item_id UNINDEXED, title, description, source_label, ocr_text, metadata, body, note
      );
      CREATE VIRTUAL TABLE IF NOT EXISTS items_fts_vocab USING fts5vocab(items_fts, 'row');
      CREATE TRIGGER items_fts_after_insert AFTER INSERT ON items BEGIN
        {row}
      END;
      CREATE TRIGGER items_fts_after_delete AFTER DELETE ON items BEGIN
        DELETE FROM items_fts WHERE rowid = old.rowid;
      END;
      CREATE TRIGGER items_fts_after_update
      AFTER UPDATE OF title, description, source_label, ocr_text, metadata, body, note ON items
      WHEN old.title IS NOT new.title OR old.description IS NOT new.description
        OR old.source_label IS NOT new.source_label OR old.ocr_text IS NOT new.ocr_text
        OR old.body IS NOT new.body OR old.note IS NOT new.note
        OR {} IS NOT {}
      BEGIN
        DELETE FROM items_fts WHERE rowid = old.rowid;
        {row}
      END;",
        words("old.metadata"),
        words("new.metadata"),
    ))?;
    db.execute(
        "INSERT OR REPLACE INTO app_settings (key, value)
         SELECT ?1, '1' WHERE EXISTS (SELECT 1 FROM items)",
        [PENDING],
    )?;
    Ok(())
}

/// Retitles imported screenshots still named after their file. A title the user changed no longer
/// equals the file name, so it is never touched, and a second run finds nothing to do.
fn tidy_screenshots(db: &Connection) -> rusqlite::Result<()> {
    // `> ''` lets SQLite search idx_items_screenshot_hash; `IS NOT NULL` would read every item.
    let mut rows = db.prepare(&format!(
        "SELECT id, title IS file_name, file_name FROM (SELECT id, title, source_label,
           CASE WHEN json_valid(metadata) THEN json_extract(metadata, '$.fileName') END AS file_name
           FROM items WHERE ({SCREENSHOT_HASH}) > '')
         WHERE title = file_name OR source_label IS NULL"
    ))?;
    let rows = rows
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<Vec<(String, bool, Option<String>)>>>()?;
    for (id, is_named_after_file, name) in rows {
        let name = name.filter(|name| is_named_after_file && !name.is_empty());
        let title = name.and_then(|name| screenshot_title(db, &name, &id).ok());
        db.execute(
            "UPDATE items SET title = COALESCE(?1, title),
             source_label = COALESCE(source_label, 'Screenshots') WHERE id = ?2",
            params![title, id],
        )?;
    }
    Ok(())
}
