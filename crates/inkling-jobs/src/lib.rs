//! Multi-lane asynchronous background job engine executing URL extraction,
//! SIMD thumbnailing, color analysis, PDF/EPUB extraction, OCR, and embeddings
//! off the UI/main thread.

pub mod handlers;
pub mod indexer;
pub mod lanes;
pub mod runner;

pub use handlers::{JobContext, JobExecError, execute_job};
pub use indexer::{IndexStep, Indexer};
pub use lanes::{JobLane, count_jobs_by_lane, lane_for_job, select_next_lane};
pub use runner::{IdleBackoff, JobRunner};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_heavy_jobs_separately_from_fast_jobs() {
        assert_eq!(lane_for_job("extract-url"), JobLane::Fast);
        assert_eq!(lane_for_job("process-image"), JobLane::Fast);
        assert_eq!(lane_for_job("extract-pdf"), JobLane::Heavy);
        assert_eq!(lane_for_job("embed-item"), JobLane::Heavy);
    }
}
