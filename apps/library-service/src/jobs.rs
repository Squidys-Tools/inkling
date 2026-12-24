//! What the app asks of the job queue, as `packages/library/src/storage/jobs.ts` answers it.
//! `queue.rs` runs them.

use crate::cards::{failed, Reply};
use crate::database::Library;
use crate::writes::{begin, new_id, now, text};
use rusqlite::{params, OptionalExtension, Row};
use serde_json::{json, Value};

/// Kinds that come and go without the windows hearing of them.
pub const SILENT: &str = "'book_cover', 'pdf_thumbnail', 'image_palette', 'image_thumbnail',
  'video_poster', 'x_post_media', 'article_images'";

pub struct Queued {
    pub id: String,
    /// False when one like it was already waiting or running.
    pub created: bool,
}

/// A change to the queue commits with the revision that says there was one. The lanes hear of it
/// now, and look once the caller, which holds the only thread, has committed.
pub fn touch(library: &Library) -> Result<(), String> {
    library
        .connection
        .execute(
            "INSERT INTO app_settings (key, value) VALUES ('job_queue_revision', '1')
             ON CONFLICT(key) DO UPDATE SET value = CAST(app_settings.value AS INTEGER) + 1",
            [],
        )
        .map_err(failed)?;
    library.queued.notify_waiters();
    Ok(())
}

/// Queues a job unless one like it is waiting or running. The caller holds the transaction, and
/// announces a job it created once that has committed.
pub fn enqueue(library: &Library, item_id: &str, kind: &str) -> Result<Queued, String> {
    let database = &library.connection;
    let waiting: Option<String> = database
        .query_row(
            "SELECT id FROM jobs WHERE item_id = ?1 AND kind = ?2
             AND status IN ('pending', 'processing')
             ORDER BY CASE status WHEN 'pending' THEN 0 ELSE 1 END, created_at DESC LIMIT 1",
            [item_id, kind],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?;
    if let Some(id) = waiting {
        return Ok(Queued { id, created: false });
    }
    let id = new_id()?;
    database
        .execute(
            "INSERT INTO jobs (id, item_id, kind, status, created_at)
             VALUES (?1, ?2, ?3, 'pending', ?4)",
            params![id, item_id, kind, now()],
        )
        .map_err(failed)?;
    touch(library)?;
    Ok(Queued { id, created: true })
}

pub fn jobs_changed(library: &Library, item_id: &str) {
    library.publish(json!({ "_tag": "JobsChanged", "itemIds": [item_id] }));
}

fn job(row: &Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": row.get::<_, String>("id")?,
        "itemId": row.get::<_, String>("item_id")?,
        "kind": row.get::<_, String>("kind")?,
        "status": row.get::<_, String>("status")?,
        "retryCount": row.get::<_, i64>("retry_count")?,
        "maxRetries": row.get::<_, i64>("max_retries")?,
        "errorMessage": row.get::<_, Option<String>>("error_message")?,
        "createdAt": row.get::<_, i64>("created_at")?,
        "startedAt": row.get::<_, Option<i64>>("started_at")?,
        "completedAt": row.get::<_, Option<i64>>("completed_at")?,
        "progressCurrent": row.get::<_, i64>("progress_current")?,
        "progressTotal": row.get::<_, Option<i64>>("progress_total")?,
        "progressMessage": row.get::<_, Option<String>>("progress_message")?,
    }))
}

/// Only each item's latest job of a kind counts toward its status.
pub fn of_items(library: &Library, input: &Value) -> Reply {
    let sql = format!(
        "SELECT * FROM (
           SELECT *, ROW_NUMBER() OVER (PARTITION BY item_id, kind ORDER BY created_at DESC, rowid DESC) AS rank
           FROM jobs WHERE item_id IN (SELECT value FROM json_each(?1)) AND kind NOT IN ({SILENT})
         ) WHERE rank = 1 ORDER BY created_at DESC"
    );
    library
        .connection
        .prepare_cached(&sql)
        .and_then(|mut statement| {
            statement
                .query_map([input["itemIds"].to_string()], job)?
                .collect()
        })
        .map(Value::Array)
        .map_err(failed)
}

pub fn active(library: &Library) -> Reply {
    let sql = format!(
        "SELECT COUNT(*) FROM jobs WHERE status IN ('pending', 'processing')
         AND kind NOT IN ({SILENT})"
    );
    library
        .connection
        .query_row(&sql, [], |row| row.get::<_, i64>(0))
        .map(|count| json!(count))
        .map_err(failed)
}

pub fn retry(library: &Library, input: &Value) -> Reply {
    let transaction = begin(library)?;
    // A failure that a newer job of its kind replaced stays failed: reviving it would run the
    // item's work twice, and the older run could land last.
    let revived: Option<(String, bool)> = transaction
        .query_row(
            &format!(
                "UPDATE jobs SET status = 'pending', error_message = NULL, started_at = NULL,
                 completed_at = NULL, worker_id = NULL, lease_until = NULL, retry_count = 0,
                 progress_current = 0, progress_message = NULL
                 WHERE id = ?1 AND status = 'failed'
                 AND NOT EXISTS (SELECT 1 FROM jobs newer WHERE newer.item_id = jobs.item_id
                   AND newer.kind = jobs.kind
                   AND (newer.created_at, newer.rowid) > (jobs.created_at, jobs.rowid))
                 RETURNING item_id, kind IN ({SILENT})"
            ),
            [text(input, "jobId").unwrap_or_default()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(failed)?;
    if revived.is_some() {
        touch(library)?;
    }
    transaction.commit().map_err(failed)?;
    if let Some((item_id, false)) = &revived {
        jobs_changed(library, item_id);
    }
    Ok(json!(revived.is_some()))
}

pub fn run_ocr(library: &Library, input: &Value) -> Reply {
    let id = text(input, "itemId").unwrap_or_default();
    let transaction = begin(library)?;
    let kind: Option<String> = transaction
        .query_row("SELECT kind FROM items WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .optional()
        .map_err(failed)?;
    let job = match kind.ok_or("item not found")?.as_str() {
        "image" => "ocr_image",
        "pdf" => "ocr_pdf_page",
        _ => return Err("OCR is only available for image and PDF items".into()),
    };
    let queued = enqueue(library, id, job)?;
    transaction.commit().map_err(failed)?;
    if queued.created {
        jobs_changed(library, id);
    }
    Ok(json!(queued.id))
}
