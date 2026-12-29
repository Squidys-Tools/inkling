use inkling_protocol::job_kind;

/// Execution lanes, each with its own workers, so slow work never stands in front
/// of the work that makes a new card look right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobLane {
    /// Page fetches, thumbnails, color analysis (keeps capture feeling instant).
    Fast,
    /// PDF and EPUB text extraction, and copying an article's pictures.
    Heavy,
    /// Text recognition, which may first wait for its model.
    Ocr,
}

/// Job kinds taken by the heavy lane.
pub const HEAVY_KINDS: &[&str] = &[
    job_kind::EXTRACT_PDF,
    job_kind::EXTRACT_EPUB,
    job_kind::ARTICLE_IMAGES,
];
/// Job kinds taken by the OCR lane.
pub const OCR_KINDS: &[&str] = &[job_kind::OCR_IMAGE, job_kind::OCR_PDF];
/// Every kind the fast lane leaves to another.
pub const SLOW_KINDS: &[&str] = &[
    job_kind::EXTRACT_PDF,
    job_kind::EXTRACT_EPUB,
    job_kind::ARTICLE_IMAGES,
    job_kind::OCR_IMAGE,
    job_kind::OCR_PDF,
];

/// Classifies a persisted job kind string into its execution lane.
#[must_use]
pub fn lane_for_job(kind: &str) -> JobLane {
    if HEAVY_KINDS.contains(&kind) {
        JobLane::Heavy
    } else if OCR_KINDS.contains(&kind) {
        JobLane::Ocr
    } else {
        JobLane::Fast
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_slow_jobs_away_from_fast_jobs() {
        assert_eq!(lane_for_job(job_kind::EXTRACT_URL), JobLane::Fast);
        assert_eq!(lane_for_job(job_kind::PROCESS_IMAGE), JobLane::Fast);
        assert_eq!(lane_for_job(job_kind::EXTRACT_PDF), JobLane::Heavy);
        assert_eq!(lane_for_job(job_kind::OCR_IMAGE), JobLane::Ocr);
        for kind in SLOW_KINDS {
            assert_ne!(lane_for_job(kind), JobLane::Fast);
        }
        assert_eq!(SLOW_KINDS.len(), HEAVY_KINDS.len() + OCR_KINDS.len());
    }
}
