//! Multi-lane asynchronous background job engine executing URL extraction,
//! SIMD thumbnailing, color analysis, PDF/EPUB extraction and OCR off the
//! UI/main thread, and the one intake for saved files.

pub mod files;
pub mod handlers;
pub mod indexer;
pub mod lanes;
pub mod runner;

pub use handlers::{JobContext, JobExecError, execute_job, read_item_text};
pub use indexer::{IndexStep, Indexer};
pub use lanes::{JobLane, lane_for_job};
pub use runner::{IdleBackoff, JobRunner, Step};
