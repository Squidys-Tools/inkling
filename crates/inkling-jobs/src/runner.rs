use crate::handlers::{JobContext, execute_job};
use crate::lanes::{JobLane, lane_for_job};
use inkling_core::now_millis;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Semaphore, watch};

const DEFAULT_LEASE_MS: i64 = 60_000;

/// Multi-lane background worker pool with separate concurrency budgets for
/// fast interactive jobs and heavy document/AI jobs.
#[derive(Debug)]
pub struct JobRunner {
    ctx: Arc<JobContext>,
    fast_permits: Arc<Semaphore>,
    heavy_permits: Arc<Semaphore>,
    poll_interval: Duration,
}

impl JobRunner {
    #[must_use]
    pub fn new(ctx: Arc<JobContext>, fast_concurrency: usize, heavy_concurrency: usize) -> Self {
        Self {
            ctx,
            fast_permits: Arc::new(Semaphore::new(fast_concurrency.max(1))),
            heavy_permits: Arc::new(Semaphore::new(heavy_concurrency.max(1))),
            poll_interval: Duration::from_millis(250),
        }
    }

    /// Returns the number of currently available permits on the fast lane.
    #[must_use]
    pub fn available_fast_permits(&self) -> usize {
        self.fast_permits.available_permits()
    }

    /// Returns the number of currently available permits on the heavy lane.
    #[must_use]
    pub fn available_heavy_permits(&self) -> usize {
        self.heavy_permits.available_permits()
    }

    /// Runs a single claim-and-execute step; returns `true` if a job was processed.
    pub async fn step_once(&self) -> bool {
        let now = now_millis();
        let _ = self.ctx.db.recover_expired_leases(now).await;
        let Ok(Some(job)) = self
            .ctx
            .db
            .claim_next_job("inkling-worker", DEFAULT_LEASE_MS)
            .await
        else {
            return false;
        };
        let semaphore = match lane_for_job(&job.kind) {
            JobLane::Fast => Arc::clone(&self.fast_permits),
            JobLane::Heavy => Arc::clone(&self.heavy_permits),
        };
        let Ok(permit) = semaphore.acquire_owned().await else {
            return false;
        };
        let result = execute_job(&self.ctx, &job).await;
        // Release the lane permit before updating job state so failures never hold or leak capacity.
        drop(permit);
        match result {
            Ok(()) => {
                let _ = self.ctx.db.complete_job(&job.id).await;
            }
            Err(err) => {
                tracing::warn!(job_id = %job.id, kind = %job.kind, error = %err, "background job failed");
                let _ = self.ctx.db.fail_job(&job.id, &err.to_string()).await;
            }
        }
        true
    }

    /// Spawns the background polling loop until `shutdown` signals `true`.
    pub fn spawn(
        self: Arc<Self>,
        mut shutdown: watch::Receiver<bool>,
    ) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            loop {
                if *shutdown.borrow() {
                    break;
                }
                if !self.step_once().await {
                    tokio::select! {
                        () = tokio::time::sleep(self.poll_interval) => {}
                        _ = shutdown.changed() => {
                            if *shutdown.borrow() {
                                break;
                            }
                        }
                    }
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_ai::HashingEmbedder;
    use inkling_core::LibraryPaths;
    use inkling_db::LibraryDb;
    use inkling_fetch::FetchOptions;
    use inkling_protocol::JobStatus;
    use inkling_protocol::rpc::CreateNoteInput;
    use tempfile::tempdir;

    #[tokio::test]
    async fn heavy_lane_errors_never_starve_fast_lane_job_processing() {
        let dir = tempdir().expect("tempdir");
        let paths = Arc::new(LibraryPaths::new(dir.path().to_path_buf()));
        paths.ensure_dirs().expect("dirs");
        let db = Arc::new(LibraryDb::open_in_memory().await.expect("db"));

        let note = db
            .create_note(CreateNoteInput {
                title: Some("Fast lane item".to_owned()),
                body: "ready".to_owned(),
                metadata: None,
                sample: Some(false),
            })
            .await
            .expect("note");

        // Create a second item with a missing asset path so the heavy extract-pdf job fails cleanly.
        let bad_pdf = db
            .create_note(CreateNoteInput {
                title: Some("Broken PDF".to_owned()),
                body: "missing asset".to_owned(),
                metadata: None,
                sample: Some(false),
            })
            .await
            .expect("bad_pdf");
        db.update_item(inkling_protocol::rpc::UpdateItemInput {
            id: bad_pdf.detail.id.clone(),
            title: None,
            description: None,
            body: None,
            body_format: None,
            note: None,
            source_url: None,
            source_label: None,
            local_asset_path: Some("assets/items/missing/does-not-exist.pdf".to_owned()),
            thumbnail_path: None,
            metadata: None,
            metadata_patch: None,
        })
        .await
        .expect("set missing asset path");

        // Enqueue a failing heavy-lane job followed by a fast-lane job.
        let heavy = db
            .enqueue_job(&bad_pdf.detail.id, "extract-pdf", 1)
            .await
            .expect("enqueue heavy");
        let fast = db
            .enqueue_job(&note.detail.id, "process-image", 1)
            .await
            .expect("enqueue fast");

        let ctx = Arc::new(JobContext {
            db: Arc::clone(&db),
            paths,
            embedder: Arc::new(HashingEmbedder::default()),
            fetch_options: FetchOptions::default(),
        });
        let runner = JobRunner::new(ctx, 2, 1);

        assert!(runner.step_once().await);
        assert_eq!(runner.available_heavy_permits(), 1);
        assert_eq!(runner.available_fast_permits(), 2);

        assert!(runner.step_once().await);
        assert_eq!(runner.available_heavy_permits(), 1);
        assert_eq!(runner.available_fast_permits(), 2);
        assert_eq!(db.active_jobs().await.expect("active"), 0);

        let jobs = db
            .jobs_for(&[bad_pdf.detail.id.clone(), note.detail.id.clone()])
            .await
            .expect("jobs_for");
        let heavy_after = jobs.iter().find(|j| j.id == heavy.id).expect("heavy job");
        let fast_after = jobs.iter().find(|j| j.id == fast.id).expect("fast job");
        assert_eq!(heavy_after.status, JobStatus::Failed);
        assert_eq!(fast_after.status, JobStatus::Completed);
    }
}
