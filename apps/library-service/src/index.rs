//! Fills the search index of a library that an update left without one, as `buildSearchIndex` in
//! `packages/library/src/storage/library.ts` does.

use crate::cards::failed;
use crate::database::Library;
use crate::log;
use crate::writes::begin;
use rusqlite::OptionalExtension;
use serde_json::json;
use std::rc::Rc;
use std::time::Duration;

/// About 50 ms of work on long articles, which is as long as a save should wait for its turn.
const BATCH: i64 = 20;
const PAUSE: Duration = Duration::from_millis(10);
/// While this setting exists the index is partial: the triggers keep every item they touch
/// indexed, and `build` adds the rest, so a library opens without waiting for it.
pub const PENDING: &str = "search_index_pending";

/// The words search matches in an item's metadata: what the user wrote or saved, never JSON keys,
/// HTML tags or bookkeeping. An imported link's tags, folders and note from the other app are the
/// user's words. `metadata.html` is the markup of `metadata.text`. Unparseable legacy metadata is
/// indexed as it is, because a JSON error here would fail the write that fired the trigger.
pub fn words(column: &str) -> String {
    format!(
        "CASE WHEN json_valid({column}) THEN (
  SELECT group_concat(atom, ' ') FROM json_tree({column})
  WHERE fullkey IN ('$.text', '$.quoteText', '$.attribution', '$.author', '$.publishedDate',
      '$.fileName', '$.sourceUrl', '$.social.authorName', '$.social.authorHandle', '$.social.text',
      '$.imported.note')
    OR (fullkey = '$.extractedText' AND atom IS NOT json_extract({column}, '$.text'))
    OR ((fullkey LIKE '$.imported.tags[%' OR fullkey LIKE '$.imported.folder[%')
      AND type = 'text')
) ELSE {column} END"
    )
}

/// Adds the newest items below this row that the index is missing. Answers where to go on.
fn batch(library: &Library, below: i64) -> Result<Option<i64>, String> {
    let transaction = begin(library)?;
    let (count, last): (i64, Option<i64>) = transaction
        .query_row(
            "SELECT COUNT(*), MIN(rowid) FROM
             (SELECT rowid FROM items WHERE rowid < ?1 ORDER BY rowid DESC LIMIT ?2)",
            [below, BATCH],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(failed)?;
    if let Some(last) = last {
        transaction
            .execute(
                &format!(
                    "INSERT INTO items_fts (rowid, item_id, title, description, source_label,
                     ocr_text, metadata, body, note)
                     SELECT rowid, id, title, description, source_label, ocr_text, {}, body, note
                     FROM items i WHERE rowid >= ?1 AND rowid < ?2
                     AND NOT EXISTS (SELECT 1 FROM items_fts f WHERE f.rowid = i.rowid)",
                    words("metadata")
                ),
                [last, below],
            )
            .map_err(failed)?;
    }
    let is_done = count < BATCH;
    if is_done {
        transaction
            .execute("DELETE FROM app_settings WHERE key = ?1", [PENDING])
            .map_err(failed)?;
    }
    transaction.commit().map_err(failed)?;
    Ok(last.filter(|_| !is_done))
}

/// Newest first, a batch at a time, so saves and reads run in between. Stopping loses nothing:
/// the next start goes on, because the setting is still there.
pub async fn build(library: Rc<Library>) {
    let is_pending = library
        .connection
        .query_row(
            "SELECT 1 FROM app_settings WHERE key = ?1",
            [PENDING],
            |_| Ok(()),
        )
        .optional();
    if !matches!(is_pending, Ok(Some(()))) {
        return;
    }
    let mut below = Some(i64::MAX);
    while let Some(from) = below {
        below = match batch(&library, from) {
            Ok(next) => next,
            Err(reason) => {
                log::failed("the search index could not be built", &reason);
                return;
            }
        };
        tokio::time::sleep(PAUSE).await;
    }
    library.publish(json!({ "_tag": "SearchIndexReady" }));
}
