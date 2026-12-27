/// Execution lanes that isolate fast user-visible enrichment from heavy CPU/AI jobs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobLane {
    /// Metadata fetch, thumbnailing, color analysis (keeps capture feeling instant).
    Fast,
    /// PDF/EPUB full-text extraction, OCR, and vector embedding inference.
    Heavy,
}

/// Classifies a persisted job kind string into its execution lane.
#[must_use]
pub fn lane_for_job(kind: &str) -> JobLane {
    match kind {
        "extract-pdf" | "extract-epub" | "ocr-image" | "embed-item" => JobLane::Heavy,
        _ => JobLane::Fast,
    }
}
