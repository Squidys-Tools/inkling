use crate::handlers::{JobContext, execute_job};
use crate::indexer::Indexer;
use crate::lanes::{JobLane, lane_for_job, select_next_lane};
use inkling_core::now_millis;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Semaphore, watch};

const DEFAULT_LEASE_MS: i64 = 60_000;
const DEFAULT_POLL_MIN: Duration = Duration::from_millis(250);
const DEFAULT_POLL_MAX: Duration = Duration::from_secs(5);

/// Adaptive exponential backoff schedule for idle worker polling loops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdleBackoff {
    min_delay: Duration,
    max_delay: Duration,
    current: Duration,
}

impl IdleBackoff {
    /// Creates a new backoff schedule starting at `min_delay` and capping at `max_delay`.
    #[must_use]
    pub fn new(min_delay: Duration, max_delay: Duration) -> Self {
        let clamped_max = max_delay.max(min_delay);
        Self {
            min_delay,
            max_delay: clamped_max,
            current: min_delay,
        }
    }

    /// Returns the delay that will be used on the next idle tick.
    #[must_use]
    pub const fn current_delay(&self) -> Duration {
        self.current
    }

    /// Resets the backoff back to `min_delay` after a job is processed.
    pub const fn on_busy(&mut self) {
        self.current = self.min_delay;
    }

    /// Returns the delay for the current idle tick and doubles the next delay up to `max_delay`.
    pub fn next_idle_delay(&mut self) -> Duration {
        let delay = self.current;
        self.current = self.current.saturating_mul(2).min(self.max_delay);
        delay
    }
}

/// Multi-lane background worker pool with separate concurrency budgets for
/// fast interactive jobs and heavy document/AI jobs.
#[derive(Debug)]
pub struct JobRunner {
    ctx: Arc<JobContext>,
    fast_permits: Arc<Semaphore>,
    heavy_permits: Arc<Semaphore>,
    poll_interval: Duration,
    max_poll_interval: Duration,
}

impl JobRunner {
    #[must_use]
    pub fn new(ctx: Arc<JobContext>, fast_concurrency: usize, heavy_concurrency: usize) -> Self {
        Self {
            ctx,
            fast_permits: Arc::new(Semaphore::new(fast_concurrency.max(1))),
            heavy_permits: Arc::new(Semaphore::new(heavy_concurrency.max(1))),
            poll_interval: DEFAULT_POLL_MIN,
            max_poll_interval: DEFAULT_POLL_MAX,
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
        if select_next_lane(
            self.available_fast_permits(),
            self.available_heavy_permits(),
        )
        .is_none()
        {
            return false;
        }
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
            JobLane::Fast => &self.fast_permits,
            JobLane::Heavy => &self.heavy_permits,
        };
        let Ok(permit) = semaphore.acquire().await else {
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

    /// Spawns the job polling loop and the search [`Indexer`](crate::Indexer) until
    /// `shutdown` signals `true`. The indexer has its own task, so a model download
    /// or a long document never holds up a capture's jobs.
    pub fn spawn(
        self: Arc<Self>,
        mut shutdown: watch::Receiver<bool>,
    ) -> tokio::task::JoinHandle<()> {
        let indexer = Indexer::new(Arc::clone(&self.ctx)).spawn(shutdown.clone());
        tokio::spawn(async move {
            let mut backoff = IdleBackoff::new(self.poll_interval, self.max_poll_interval);
            loop {
                if *shutdown.borrow() {
                    break;
                }
                if self.step_once().await {
                    backoff.on_busy();
                } else {
                    let delay = backoff.next_idle_delay();
                    tokio::select! {
                        () = tokio::time::sleep(delay) => {}
                        _ = shutdown.changed() => {
                            if *shutdown.borrow() {
                                break;
                            }
                        }
                    }
                }
            }
            let _ = indexer.await;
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

    #[test]
    fn idle_backoff_doubles_until_cap_and_resets_when_busy() {
        let mut backoff = IdleBackoff::new(Duration::from_millis(100), Duration::from_millis(500));
        assert_eq!(backoff.current_delay(), Duration::from_millis(100));
        assert_eq!(backoff.next_idle_delay(), Duration::from_millis(100));
        assert_eq!(backoff.next_idle_delay(), Duration::from_millis(200));
        assert_eq!(backoff.next_idle_delay(), Duration::from_millis(400));
        assert_eq!(backoff.next_idle_delay(), Duration::from_millis(500));
        assert_eq!(backoff.next_idle_delay(), Duration::from_millis(500));

        backoff.on_busy();
        assert_eq!(backoff.current_delay(), Duration::from_millis(100));
        assert_eq!(backoff.next_idle_delay(), Duration::from_millis(100));
    }
}
