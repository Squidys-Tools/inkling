//! Multi-lane asynchronous background job engine executing URL extraction,
//! SIMD thumbnailing, color analysis, PDF/EPUB extraction, OCR, and embeddings
//! off the UI/main thread.

pub mod handlers;
pub mod lanes;
pub mod runner;

pub use handlers::{JobContext, JobExecError, execute_job};
pub use lanes::{JobLane, count_jobs_by_lane, lane_for_job, select_next_lane};
pub use runner::{IdleBackoff, JobRunner};

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_ai::{Embedder, HashingEmbedder};
    use inkling_core::LibraryPaths;
    use inkling_db::LibraryDb;
    use inkling_fetch::FetchOptions;
    use inkling_protocol::SimilarityBy;
    use inkling_protocol::rpc::CreateNoteInput;
    use std::sync::Arc;
    use tempfile::tempdir;

    #[test]
    fn routes_heavy_jobs_separately_from_fast_jobs() {
        assert_eq!(lane_for_job("extract-url"), JobLane::Fast);
        assert_eq!(lane_for_job("process-image"), JobLane::Fast);
        assert_eq!(lane_for_job("extract-pdf"), JobLane::Heavy);
        assert_eq!(lane_for_job("embed-item"), JobLane::Heavy);
    }

    #[tokio::test]
    async fn runner_processes_embed_item_job_end_to_end() {
        let dir = tempdir().expect("tempdir");
        let paths = Arc::new(LibraryPaths::new(dir.path().to_path_buf()));
        paths.ensure_dirs().expect("dirs");
        let db = Arc::new(LibraryDb::open_in_memory().await.expect("db"));

        let note = db
            .create_note(CreateNoteInput {
                title: Some("Systems Architecture".to_owned()),
                body: "Rust multi-lane job queue with SeaORM".to_owned(),
                metadata: None,
                sample: Some(false),
            })
            .await
            .expect("note");

        let _ = db
            .enqueue_job(&note.detail.id, "embed-item", 3)
            .await
            .expect("enqueue");

        let ctx = Arc::new(JobContext {
            db: Arc::clone(&db),
            paths,
            embedder: Arc::new(HashingEmbedder::default()),
            fetch_options: FetchOptions::default(),
        });
        let runner = JobRunner::new(ctx, 2, 1);
        assert!(runner.step_once().await);
        assert_eq!(db.active_jobs().await.expect("active"), 0);

        let hits = db
            .search_by_vector(
                &HashingEmbedder::default()
                    .embed("Rust multi-lane job queue")
                    .expect("q"),
                SimilarityBy::Text,
                5,
            )
            .await
            .expect("vector search");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, note.detail.id);
    }
}
