use inkling_core::now_millis;
use inkling_server::AppState;
use std::time::Duration;
use tokio::sync::watch;

const WORKER_ID: &str = "inkling-worker-0";
const LEASE_MS: i64 = 60_000;

/// Background leased-job supervisor that recovers expired leases and processes queued jobs.
pub(crate) async fn run_job_loop(state: AppState, mut shutdown: watch::Receiver<bool>) {
    let mut ticker = tokio::time::interval(Duration::from_millis(500));
    loop {
        tokio::select! {
            _ = shutdown.changed() => {
                if *shutdown.borrow() {
                    tracing::info!("job worker shutting down");
                    break;
                }
            }
            _ = ticker.tick() => {
                if let Err(err) = state.db.recover_expired_leases(now_millis()).await {
                    tracing::warn!(error = %err, "failed to recover expired job leases");
                }
                while let Ok(Some(job)) = state.db.claim_next_job(WORKER_ID, LEASE_MS).await {
                    tracing::debug!(job_id = %job.id, kind = %job.kind, item_id = %job.item_id, "claimed job");
                    if let Err(err) = state.db.complete_job(&job.id).await {
                        tracing::warn!(job_id = %job.id, error = %err, "failed to complete job");
                    }
                }
            }
        }
    }
}
