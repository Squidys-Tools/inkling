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
        let Ok(_permit) = semaphore.acquire_owned().await else {
            return false;
        };
        match execute_job(&self.ctx, &job).await {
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
