use crate::files::repair_file_notes;
use crate::handlers::{JobContext, execute_job};
use crate::indexer::Indexer;
use crate::lanes::{HEAVY_KINDS, JobLane, OCR_KINDS, SLOW_KINDS};
use inkling_ai::ImageEmbedder;
use inkling_core::now_millis;
use inkling_db::repo::jobs::JobKinds;
use inkling_protocol::{Job, LibraryChange};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{broadcast, watch};

const DEFAULT_LEASE_MS: i64 = 60_000;
/// How often a running job's lease is renewed, so no other worker takes it over.
const HEARTBEAT: Duration = Duration::from_secs(20);
const DEFAULT_POLL_MIN: Duration = Duration::from_millis(250);
const DEFAULT_POLL_MAX: Duration = Duration::from_secs(5);
const WORKER: &str = "inkling-worker";
/// How long a lane waits after finding its model missing, at first and at most.
const FIRST_MODEL_RETRY: Duration = Duration::from_secs(30);
const LAST_MODEL_RETRY: Duration = Duration::from_secs(300);

/// What one worker step did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// No job was waiting.
    Idle,
    /// A job ran, and completed or failed.
    Ran,
    /// A job went back to the queue to wait for its model.
    Waiting,
}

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

/// Resolves once shutdown is signalled, or its sender is gone.
async fn stopped(shutdown: &mut watch::Receiver<bool>) {
    let _ = shutdown.wait_for(|stop| *stop).await;
}

/// Multi-lane background worker pool. Each lane has its own workers.
#[derive(Debug)]
pub struct JobRunner {
    ctx: Arc<JobContext>,
    fast_workers: usize,
    heavy_workers: usize,
    changes: Option<broadcast::Sender<LibraryChange>>,
    pictures: Option<Arc<dyn ImageEmbedder>>,
    poll_interval: Duration,
    max_poll_interval: Duration,
}

impl JobRunner {
    #[must_use]
    pub fn new(ctx: Arc<JobContext>, fast_workers: usize, heavy_workers: usize) -> Self {
        Self {
            ctx,
            fast_workers: fast_workers.max(1),
            heavy_workers: heavy_workers.max(1),
            changes: None,
            pictures: None,
            poll_interval: DEFAULT_POLL_MIN,
            max_poll_interval: DEFAULT_POLL_MAX,
        }
    }

    /// Also looks at pictures, so that ones that look alike are found.
    #[must_use]
    pub fn with_pictures(mut self, model: Arc<dyn ImageEmbedder>) -> Self {
        self.pictures = Some(model);
        self
    }

    /// Announces each job's progress, so that a card changes when its job does.
    #[must_use]
    pub fn with_changes(mut self, changes: broadcast::Sender<LibraryChange>) -> Self {
        self.changes = Some(changes);
        self
    }

    fn announce(&self, change: LibraryChange) {
        if let Some(changes) = &self.changes {
            // Sending fails only when nobody is listening.
            let _ = changes.send(change);
        }
    }

    fn announce_job(&self, job: &Job) {
        self.announce(LibraryChange::JobsChanged {
            item_ids: vec![job.item_id.clone()],
        });
    }

    fn announce_item(&self, id: String) {
        self.announce(LibraryChange::ItemsChanged { ids: vec![id] });
    }

    async fn claim(&self, lane: JobLane) -> Option<Job> {
        let kinds = match lane {
            JobLane::Fast => JobKinds::Except(SLOW_KINDS),
            JobLane::Heavy => JobKinds::Only(HEAVY_KINDS),
            JobLane::Ocr => JobKinds::Only(OCR_KINDS),
        };
        let _ = self.ctx.db.recover_expired_leases(now_millis()).await;
        self.ctx
            .db
            .claim_next_job_of(WORKER, DEFAULT_LEASE_MS, kinds)
            .await
            .ok()
            .flatten()
    }

    /// Renews a job's lease for as long as it is polled.
    async fn keep_leased(&self, job_id: &str) {
        loop {
            tokio::time::sleep(HEARTBEAT).await;
            let _ = self
                .ctx
                .db
                .heartbeat_job(job_id, WORKER, DEFAULT_LEASE_MS)
                .await;
        }
    }

    /// Runs a claimed job to its end, keeping its lease alive meanwhile.
    async fn run(&self, job: Job) -> Step {
        self.announce_job(&job);
        // Both are polled together: a heartbeat awaited on its own could wait for the
        // database connection that the paused job is holding.
        let result = tokio::select! {
            result = execute_job(&self.ctx, &job) => result,
            () = self.keep_leased(&job.id) => return Step::Ran,
        };
        let step = match result {
            Ok(()) => {
                let _ = self.ctx.db.complete_job(&job.id).await;
                Step::Ran
            }
            Err(error) if error.is_waiting_for_model() => {
                tracing::warn!(job_id = %job.id, kind = %job.kind, %error, "background job is waiting");
                let _ = self.ctx.db.release_job(&job.id).await;
                Step::Waiting
            }
            Err(error) => {
                tracing::warn!(job_id = %job.id, kind = %job.kind, %error, "background job failed");
                let _ = self.ctx.db.fail_job(&job.id, &error.to_string()).await;
                Step::Ran
            }
        };
        self.announce_item(job.item_id.clone());
        self.announce_job(&job);
        step
    }

    /// Claims and runs one job from `lane`.
    pub async fn step(&self, lane: JobLane) -> Step {
        match self.claim(lane).await {
            Some(job) => self.run(job).await,
            None => Step::Idle,
        }
    }

    /// Runs one job from the first lane that has one; returns `true` if it did.
    pub async fn step_once(&self) -> bool {
        for lane in [JobLane::Fast, JobLane::Heavy, JobLane::Ocr] {
            if self.step(lane).await != Step::Idle {
                return true;
            }
        }
        false
    }

    /// One worker of `lane`, until `shutdown` signals `true`.
    async fn work(self: Arc<Self>, lane: JobLane, mut shutdown: watch::Receiver<bool>) {
        let mut backoff = IdleBackoff::new(self.poll_interval, self.max_poll_interval);
        let mut model = IdleBackoff::new(FIRST_MODEL_RETRY, LAST_MODEL_RETRY);
        while !*shutdown.borrow() {
            let Some(job) = self.claim(lane).await else {
                let delay = backoff.next_idle_delay();
                tokio::select! {
                    () = tokio::time::sleep(delay) => {}
                    () = stopped(&mut shutdown) => {}
                }
                continue;
            };
            backoff.on_busy();
            let id = job.id.clone();
            // A long read must not hold up quitting; it starts again next time.
            let step = tokio::select! {
                step = self.run(job) => Some(step),
                () = stopped(&mut shutdown) => None,
            };
            // Released only once the job's future, and what it held, is gone.
            let Some(step) = step else {
                let _ = self.ctx.db.release_job(&id).await;
                break;
            };
            if step == Step::Waiting {
                let delay = model.next_idle_delay();
                tokio::select! {
                    () = tokio::time::sleep(delay) => {}
                    () = stopped(&mut shutdown) => {}
                }
            } else {
                model.on_busy();
            }
        }
    }

    /// Spawns every lane's workers and the search [`Indexer`](crate::Indexer) until
    /// `shutdown` signals `true`. The indexer has its own task, so a model download
    /// or a long document never holds up a capture's jobs.
    pub fn spawn(self: Arc<Self>, shutdown: watch::Receiver<bool>) -> tokio::task::JoinHandle<()> {
        let mut indexer = Indexer::new(Arc::clone(&self.ctx));
        if let Some(pictures) = &self.pictures {
            indexer = indexer.with_pictures(Arc::clone(pictures));
        }
        let indexer = indexer.spawn(shutdown.clone());
        tokio::spawn(async move {
            match repair_file_notes(&self.ctx.db, &self.ctx.paths).await {
                Ok(repaired) => {
                    for id in repaired {
                        self.announce_item(id);
                    }
                }
                Err(error) => tracing::warn!(%error, "added files could not be repaired"),
            }
            let lanes = std::iter::repeat_n(JobLane::Fast, self.fast_workers)
                .chain(std::iter::repeat_n(JobLane::Heavy, self.heavy_workers))
                // One reader: recognition already uses every core.
                .chain([JobLane::Ocr]);
            let workers: Vec<_> = lanes
                .map(|lane| tokio::spawn(Arc::clone(&self).work(lane, shutdown.clone())))
                .collect();
            for worker in workers {
                let _ = worker.await;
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
    async fn a_failing_heavy_job_leaves_the_fast_lane_working() {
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
            ocr: Arc::new(inkling_ocr::PaddleEngine::new(dir.path())),
            fetch_options: FetchOptions::default(),
        });
        let runner = JobRunner::new(ctx, 2, 1);

        assert!(runner.step_once().await);

        assert!(runner.step_once().await);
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
