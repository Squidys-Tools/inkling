//! Running the persisted queue: who holds which job and until when, as
//! `packages/library/src/storage/jobs.ts` keeps it.

use crate::cards::failed;
use crate::database::Library;
use crate::jobs::{enqueue, jobs_changed, touch, SILENT};
use crate::writes::{begin, now};
use rusqlite::{params, types::Value as Sql, OptionalExtension, Params};
use serde_json::json;

pub const LEASE_MILLIS: i64 = 5 * 60 * 1000;
const RETRY_DELAYS_MILLIS: [i64; 3] = [10_000, 30_000, 90_000];
/// The row only while this lane still holds it: a deleted item takes its jobs along.
const HELD: &str = "id = ?1 AND status = 'processing' AND worker_id = ?2";

/// Why a job did not finish.
#[derive(Debug)]
pub struct Stopped {
    pub reason: String,
    /// Trying again would fail the same way.
    pub permanent: bool,
}

impl Stopped {
    /// A picture that no program here can read.
    pub fn unreadable() -> Self {
        Stopped {
            reason: "this image could not be read".to_string(),
            permanent: true,
        }
    }
}

impl From<String> for Stopped {
    fn from(reason: String) -> Self {
        Stopped {
            reason,
            permanent: false,
        }
    }
}

/// A job one lane holds.
pub struct Job {
    pub id: String,
    pub item_id: String,
    pub kind: String,
    pub worker_id: String,
}

impl Job {
    fn announce(&self, library: &Library) {
        if !SILENT.contains(&format!("'{}'", self.kind)) {
            jobs_changed(library, &self.item_id);
        }
    }

    /// Changes the held row. False when this lane no longer holds it.
    fn update(&self, library: &Library, set: &str, values: Vec<Sql>) -> Result<bool, String> {
        let held = [self.id.clone().into(), self.worker_id.clone().into()];
        let changed = library
            .connection
            .prepare_cached(&format!("UPDATE jobs SET {set} WHERE {HELD}"))
            .and_then(|mut statement| {
                statement.execute(rusqlite::params_from_iter(held.into_iter().chain(values)))
            })
            .map_err(failed)?;
        Ok(changed > 0)
    }

    fn write(&self, library: &Library, set: &str, values: Vec<Sql>) -> Result<bool, String> {
        let held = self.update(library, set, values)?;
        if held {
            self.announce(library);
        }
        Ok(held)
    }

    /// As `write`, for a change that other lanes or a wait for idle must hear of.
    fn settle(&self, library: &Library, set: &str, values: Vec<Sql>) -> Result<bool, String> {
        let transaction = begin(library)?;
        let held = self.update(library, set, values)?;
        if held {
            touch(library)?;
        }
        transaction.commit().map_err(failed)?;
        if held {
            self.announce(library);
        }
        Ok(held)
    }

    pub fn renew(&self, library: &Library) -> Result<bool, String> {
        let until = now() + LEASE_MILLIS;
        self.write(library, "lease_until = ?3", vec![until.into()])
    }

    pub fn complete(&self, library: &Library) -> Result<bool, String> {
        self.settle(
            library,
            "status = 'completed', completed_at = ?3, error_message = NULL,
             started_at = COALESCE(started_at, ?3), worker_id = NULL, lease_until = NULL,
             progress_current = COALESCE(progress_total, progress_current), progress_message = NULL",
            vec![now().into()],
        )
    }

    /// Tries again after a while, or gives up when that is `permanent` or once too often.
    pub fn fail(&self, library: &Library, error: &str, permanent: bool) -> Result<bool, String> {
        let at = now();
        let retries: Option<i64> = library
            .connection
            .query_row(
                &format!("SELECT retry_count FROM jobs WHERE {HELD} AND retry_count < max_retries"),
                [&self.id, &self.worker_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(failed)?;
        let error = Sql::from(error.to_string());
        match retries.filter(|_| !permanent) {
            Some(retries) => {
                let delay = RETRY_DELAYS_MILLIS[(retries as usize).min(2)];
                self.settle(
                    library,
                    "status = 'pending', error_message = ?3, started_at = COALESCE(started_at, ?4),
                     retry_count = retry_count + 1, worker_id = NULL, lease_until = ?4 + ?5,
                     progress_current = 0, progress_message = NULL",
                    vec![error, at.into(), delay.into()],
                )
            }
            None => self.settle(
                library,
                "status = 'failed', error_message = ?3, progress_message = ?3, completed_at = ?4,
                 started_at = COALESCE(started_at, ?4), worker_id = NULL, lease_until = NULL",
                vec![error, at.into()],
            ),
        }
    }

    pub fn progress(
        &self,
        library: &Library,
        current: i64,
        total: i64,
        message: &str,
    ) -> Result<bool, String> {
        let current = current.max(0);
        self.write(
            library,
            "progress_current = ?3, progress_total = ?4, progress_message = ?5",
            vec![
                current.into(),
                total.max(current).into(),
                message.to_string().into(),
            ],
        )
    }
}

/// Takes the next job of these kinds. An item's jobs among `item_kinds` run one at a time in the
/// order queued, so its embedding waits for its OCR text, and a waiting retry holds back the ones
/// after it. Across items the newest goes first, so a fresh save is indexed ahead of a backlog.
pub fn claim(
    library: &Library,
    worker_id: &str,
    kinds: &[&str],
    item_kinds: &[&str],
) -> Result<Option<Job>, String> {
    let at = now();
    let claimed = library
        .connection
        .prepare_cached(
            "UPDATE jobs SET status = 'processing', started_at = ?1, worker_id = ?2,
             lease_until = ?1 + ?3, progress_current = 0, progress_message = NULL
             WHERE id = (SELECT id FROM jobs WHERE status = 'pending'
               AND kind IN (SELECT value FROM json_each(?4))
               AND (lease_until IS NULL OR lease_until <= ?1)
               AND NOT EXISTS (SELECT 1 FROM jobs busy WHERE busy.item_id = jobs.item_id
                 AND busy.status = 'processing'
                 AND busy.kind IN (SELECT value FROM json_each(?5)))
               AND NOT EXISTS (SELECT 1 FROM jobs earlier WHERE earlier.item_id = jobs.item_id
                 AND earlier.status = 'pending'
                 AND earlier.kind IN (SELECT value FROM json_each(?5))
                 AND (earlier.created_at, earlier.rowid) < (jobs.created_at, jobs.rowid))
               ORDER BY created_at DESC, rowid ASC LIMIT 1)
             RETURNING id, item_id, kind",
        )
        .and_then(|mut statement| {
            let values = params![
                at,
                worker_id,
                LEASE_MILLIS,
                json!(kinds).to_string(),
                json!(item_kinds).to_string()
            ];
            statement
                .query_row(values, |row| {
                    Ok(Job {
                        id: row.get(0)?,
                        item_id: row.get(1)?,
                        kind: row.get(2)?,
                        worker_id: worker_id.to_string(),
                    })
                })
                .optional()
        })
        .map_err(failed)?;
    if let Some(job) = &claimed {
        job.announce(library);
    }
    Ok(claimed)
}

/// Hands back what a service that is gone was running, and queues what an older inkling left to
/// be indexed again. One service holds a library at a time, so at its start no job is running.
pub fn recover(library: &Library) -> Result<(), String> {
    let transaction = begin(library)?;
    let recovered = transaction
        .execute(
            "UPDATE jobs SET status = 'pending', started_at = NULL, error_message = NULL,
             worker_id = NULL, lease_until = NULL, progress_current = 0, progress_message = NULL
             WHERE status = 'processing'",
            [],
        )
        .map_err(failed)?;
    if recovered > 0 {
        touch(library)?;
    }
    embed_again(
        library,
        "SELECT e.item_id FROM item_embeddings e JOIN items i ON i.id = e.item_id
         WHERE e.kind = 'image' AND e.model != ?1 AND i.kind = 'image'",
        [crate::search::IMAGE_MODEL],
    )?;
    // Once per library: text long enough that an older inkling embedded only its start.
    const LONG_TEXT: &str = "long_text_embeddings_v1";
    let marked = transaction
        .execute(
            "INSERT OR IGNORE INTO app_settings (key, value) VALUES (?1, '1')",
            [LONG_TEXT],
        )
        .map_err(failed)?;
    if marked > 0 {
        embed_again(
            library,
            "SELECT e.item_id FROM item_embeddings e JOIN items i ON i.id = e.item_id
             WHERE e.kind = 'text' AND i.archived = 0
             AND length(coalesce(i.title, '')) + length(coalesce(i.description, ''))
               + length(i.body) + length(i.ocr_text) + length(i.metadata) >= 8000",
            [],
        )?;
    }
    transaction.commit().map_err(failed)
}

fn embed_again(library: &Library, which: &str, values: impl Params) -> Result<(), String> {
    for id in crate::cards::strings(library, which, values)? {
        enqueue(library, &id, "generate_embedding")?;
    }
    Ok(())
}

fn revision(library: &Library) -> Result<i64, String> {
    library
        .connection
        .query_row(
            "SELECT COALESCE((SELECT CAST(value AS INTEGER) FROM app_settings
             WHERE key = 'job_queue_revision'), 0)",
            [],
            |row| row.get(0),
        )
        .map_err(failed)
}

/// Looks once through the library for cards missing something an older inkling did not make.
/// It queues one job at a time, so a large library catches up without crowding out new saves.
pub struct Backfill {
    passes: [(&'static str, &'static str, Option<i64>); 3],
}

const MISSING_PALETTE: &str = "kind = 'image' AND thumbnail_path IS NOT NULL
  AND (json_type(metadata, '$.palette') IS NULL
    OR NOT EXISTS (SELECT 1 FROM item_colors WHERE item_id = items.id))";
const MISSING_POSTER: &str = "kind = 'video' AND thumbnail_path IS NULL AND local_asset_path != ''";
const MISSING_PAGE: &str = "kind = 'pdf' AND thumbnail_path IS NULL AND local_asset_path != ''";

impl Backfill {
    pub fn new() -> Self {
        Backfill {
            passes: [
                ("image_palette", MISSING_PALETTE, Some(0)),
                ("video_poster", MISSING_POSTER, Some(0)),
                ("pdf_thumbnail", MISSING_PAGE, Some(0)),
            ],
        }
    }

    pub fn next(&mut self, library: &Library) -> Result<(), String> {
        if library.missing_pdf_page.take() {
            self.passes[2].2 = Some(0);
        }
        for (kind, missing, after) in &mut self.passes {
            let Some(from) = *after else { continue };
            let found: Option<(i64, String)> = library
                .connection
                .query_row(
                    &format!(
                        "SELECT rowid, id FROM items WHERE {missing} AND rowid > ?1
                         AND NOT EXISTS (SELECT 1 FROM jobs WHERE item_id = items.id
                           AND kind = ?2 AND status = 'failed')
                         ORDER BY rowid LIMIT 1"
                    ),
                    params![from, *kind],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(failed)?;
            *after = found.as_ref().map(|(rowid, _)| *rowid);
            if let Some((_, id)) = found {
                let transaction = begin(library)?;
                enqueue(library, &id, kind)?;
                return transaction.commit().map_err(failed);
            }
        }
        Ok(())
    }

    /// The revision a scan starts from, to say what it saw once it is done.
    pub fn start(library: &Library) -> Result<i64, String> {
        revision(library)
    }

    pub fn finish(library: &Library, seen: i64) {
        library.scanned.set(Some(seen));
        library.settled.notify_waiters();
    }
}

/// Waits until no job is left and a scan has found nothing to queue since the last change.
pub async fn idle(library: &Library) -> Result<(), String> {
    loop {
        let settled = library.settled.notified();
        let unfinished: i64 = library
            .connection
            .query_row(
                "SELECT COUNT(*) FROM jobs WHERE status IN ('pending', 'processing')",
                [],
                |row| row.get(0),
            )
            .map_err(failed)?;
        let scanned = library.scanned.get();
        if unfinished == 0 && scanned.is_some_and(|seen| Ok(seen) >= revision(library)) {
            return Ok(());
        }
        settled.await;
    }
}
