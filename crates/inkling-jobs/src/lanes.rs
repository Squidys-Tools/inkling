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

/// Selects the next lane with available capacity without allocating, prioritizing
/// the interactive `Fast` lane whenever permits are available.
#[must_use]
pub const fn select_next_lane(fast_available: usize, heavy_available: usize) -> Option<JobLane> {
    if fast_available > 0 {
        Some(JobLane::Fast)
    } else if heavy_available > 0 {
        Some(JobLane::Heavy)
    } else {
        None
    }
}

/// Counts `(fast, heavy)` job kinds in a single zero-allocation pass.
#[must_use]
pub fn count_jobs_by_lane(kinds: &[&str]) -> (usize, usize) {
    let mut fast = 0_usize;
    let mut heavy = 0_usize;
    for kind in kinds {
        match lane_for_job(kind) {
            JobLane::Fast => fast += 1,
            JobLane::Heavy => heavy += 1,
        }
    }
    (fast, heavy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_next_lane_and_counts_kinds_without_allocating() {
        assert_eq!(select_next_lane(2, 1), Some(JobLane::Fast));
        assert_eq!(select_next_lane(0, 1), Some(JobLane::Heavy));
        assert_eq!(select_next_lane(0, 0), None);

        let counts = count_jobs_by_lane(&[
            "extract-url",
            "process-image",
            "extract-pdf",
            "embed-item",
            "ocr-image",
        ]);
        assert_eq!(counts, (2, 3));
    }
}
