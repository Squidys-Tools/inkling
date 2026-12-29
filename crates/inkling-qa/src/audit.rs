//! Automated QA auditor: WAI-ARIA `a11y_audit`, Rune `key_warnings`, occlusion (`drawn_above`),
//! interactive sibling overlap / stuck-button detection, viewport bounds, PNG pixel luminance &
//! variance verification, and perceptual before/after PNG diffing.

use std::path::Path;

use inkling_app::state::InklingApp;
use rune::Runtime;
use serde::{Deserialize, Serialize};

/// Severity of an automated QA audit finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Severity {
    Error,
    Warning,
}

/// Single diagnostic issue emitted by [`audit_runtime`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditFinding {
    pub severity: Severity,
    pub rule: String,
    pub target: String,
    pub message: String,
}

/// Full structured report from auditing one rendered frame of [`InklingApp`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AuditReport {
    pub findings: Vec<AuditFinding>,
    pub checked_keys: usize,
    pub checked_pairs: usize,
    pub a11y_issue_count: usize,
    pub key_warning_count: usize,
}

impl AuditReport {
    /// Returns `true` if zero `Error`-severity findings occurred.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        !self.findings.iter().any(|f| f.severity == Severity::Error)
    }

    /// Number of error findings.
    #[must_use]
    pub fn error_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == Severity::Error)
            .count()
    }

    /// Number of warning findings.
    #[must_use]
    pub fn warning_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == Severity::Warning)
            .count()
    }
}

/// Visual pixel audit summary for a headless rendered PNG screenshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageAudit {
    pub width: u32,
    pub height: u32,
    pub mean_luma: f64,
    pub luma_stddev: f64,
    pub distinct_rgb_buckets: usize,
    pub is_blank_or_frozen: bool,
}

/// Perceptual comparison between two rendered PNG screenshots (e.g. before vs after a polish pass).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageDiff {
    pub width: u32,
    pub height: u32,
    pub changed_pixels: u64,
    pub changed_percent: f64,
    pub rmse: f64,
}

/// Audits a live Rune frame for accessibility, key hygiene, visibility, and occlusion.
///
/// Runs `a11y_audit`, checks `key_warnings`, verifies every critical key is presented inside
/// `viewport` with non-zero area and unoccluded (`drawn_above`), and checks pairwise sibling
/// overlap across `peer_groups` so interactive controls never collide or stick together.
#[must_use]
pub fn audit_runtime(
    rt: &Runtime<InklingApp>,
    viewport: (f32, f32),
    must_be_visible_and_unoccluded: &[&str],
) -> AuditReport {
    audit_runtime_with_peers(rt, viewport, must_be_visible_and_unoccluded, &[])
}

/// Full runtime audit including explicit sibling peer-group non-overlap checks.
#[must_use]
pub fn audit_runtime_with_peers(
    rt: &Runtime<InklingApp>,
    viewport: (f32, f32),
    must_be_visible_and_unoccluded: &[&str],
    peer_groups: &[&[&str]],
) -> AuditReport {
    let mut report = AuditReport::default();
    collect_a11y_findings(rt, &mut report);
    collect_key_warnings(rt, &mut report);
    audit_required_keys(rt, viewport, must_be_visible_and_unoccluded, &mut report);
    audit_sibling_overlap(rt, peer_groups, &mut report);
    report
}

fn collect_a11y_findings(rt: &Runtime<InklingApp>, report: &mut AuditReport) {
    let a11y_issues = rt.a11y_audit();
    report.a11y_issue_count = a11y_issues.len();
    for issue in a11y_issues {
        let role = issue.role;
        report.findings.push(AuditFinding {
            severity: Severity::Warning,
            rule: format!("a11y::{:?}", issue.rule),
            target: issue.key.unwrap_or_else(|| format!("role={role}")),
            message: issue.detail,
        });
    }
}

fn collect_key_warnings(rt: &Runtime<InklingApp>, report: &mut AuditReport) {
    if let Some(warnings) = rt.key_warnings() {
        report.key_warning_count = warnings.len();
        for warn in warnings {
            report.findings.push(AuditFinding {
                severity: Severity::Error,
                rule: "rune::key_warning".to_owned(),
                target: "tree".to_owned(),
                message: warn.clone(),
            });
        }
    }
}

fn audit_required_keys(
    rt: &Runtime<InklingApp>,
    viewport: (f32, f32),
    must_be_visible_and_unoccluded: &[&str],
    report: &mut AuditReport,
) {
    for &key in must_be_visible_and_unoccluded {
        report.checked_keys += 1;
        let Some((rect, opacity)) = rt.presented(key) else {
            report.findings.push(AuditFinding {
                severity: Severity::Error,
                rule: "layout::missing_key".to_owned(),
                target: key.to_owned(),
                message: format!("expected interactive element `{key}` to be presented"),
            });
            continue;
        };
        let [x, y, w, h] = rect;
        if w <= 1.0 || h <= 1.0 {
            report.findings.push(AuditFinding {
                severity: Severity::Error,
                rule: "layout::zero_area".to_owned(),
                target: key.to_owned(),
                message: format!("element `{key}` collapsed to {w:.1}x{h:.1}"),
            });
        }
        if opacity <= 0.05 {
            report.findings.push(AuditFinding {
                severity: Severity::Error,
                rule: "layout::invisible".to_owned(),
                target: key.to_owned(),
                message: format!("element `{key}` has near-zero opacity {opacity:.2}"),
            });
        }
        if x < -2.0 || y < -2.0 || (x + w) > (viewport.0 + 2.0) || (y + h) > (viewport.1 + 2.0) {
            report.findings.push(AuditFinding {
                severity: Severity::Error,
                rule: "layout::clipped_outside_viewport".to_owned(),
                target: key.to_owned(),
                message: format!(
                    "element `{key}` rect [{x:.1}, {y:.1}, {w:.1}, {h:.1}] extends outside viewport {}x{}",
                    viewport.0, viewport.1
                ),
            });
        }
        let occluders = rt.drawn_above(key);
        if !occluders.is_empty() && rt.state.modal.is_none() {
            report.findings.push(AuditFinding {
                severity: Severity::Warning,
                rule: "layout::occluded".to_owned(),
                target: key.to_owned(),
                message: format!(
                    "element `{key}` has {} occluding layer(s) drawn above it",
                    occluders.len()
                ),
            });
        }
    }
}

fn audit_sibling_overlap(
    rt: &Runtime<InklingApp>,
    peer_groups: &[&[&str]],
    report: &mut AuditReport,
) {
    for group in peer_groups {
        let mut rects: Vec<(&str, [f32; 4])> = Vec::new();
        for &key in *group {
            if let Some((rect, opacity)) = rt.presented(key)
                && opacity > 0.1
                && rect[2] > 1.0
                && rect[3] > 1.0
            {
                rects.push((key, rect));
            }
        }
        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                report.checked_pairs += 1;
                let (ka, a) = rects[i];
                let (kb, b) = rects[j];
                let overlap_x = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
                let overlap_y = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
                if overlap_x > 0.5 && overlap_y > 0.5 {
                    report.findings.push(AuditFinding {
                        severity: Severity::Error,
                        rule: "layout::sibling_overlap".to_owned(),
                        target: format!("{ka} <-> {kb}"),
                        message: format!(
                            "interactive peers `{ka}` and `{kb}` overlap by {overlap_x:.1}x{overlap_y:.1}pt"
                        ),
                    });
                }
            }
        }
    }
}

/// Decodes a headless PNG screenshot and verifies it is not blank, solid-black, or frozen,
/// and checks that dark/light themes match expected background luminance.
pub fn audit_png_file(path: &Path, expect_dark: bool) -> Result<ImageAudit, String> {
    const INV_255: f64 = 1.0 / 255.0;
    const LUMA_R: f64 = 0.2126 * INV_255;
    const LUMA_G: f64 = 0.7152 * INV_255;
    const LUMA_B: f64 = 0.0722 * INV_255;

    let img = image::open(path)
        .map_err(|e| format!("failed to decode PNG {}: {e}", path.display()))?
        .to_rgb8();
    let (width, height) = img.dimensions();
    if width == 0 || height == 0 {
        return Err("PNG has zero dimensions".to_owned());
    }

    let mut sum = 0.0_f64;
    let mut sum_sq = 0.0_f64;
    let mut count = 0_u64;
    // 16 x 16 x 16 = 4096 possible quantized RGB buckets fit in a 512-byte stack bitset.
    let mut bucket_bits = [0_u64; 64];

    for pixel in img.as_raw().as_chunks::<3>().0 {
        let r = f64::from(pixel[0]);
        let g = f64::from(pixel[1]);
        let b = f64::from(pixel[2]);
        let luma = LUMA_R * r + LUMA_G * g + LUMA_B * b;
        sum += luma;
        sum_sq += luma * luma;
        count += 1;
        let bucket = ((usize::from(pixel[0] >> 4)) << 8)
            | ((usize::from(pixel[1] >> 4)) << 4)
            | usize::from(pixel[2] >> 4);
        bucket_bits[bucket >> 6] |= 1_u64 << (bucket & 63);
    }

    let distinct_buckets: usize = bucket_bits
        .iter()
        .map(|word| word.count_ones() as usize)
        .sum();

    #[allow(clippy::cast_precision_loss)]
    let n = count.max(1) as f64;
    let mean_luma = sum / n;
    let variance = (sum_sq / n - mean_luma * mean_luma).max(0.0);
    let luma_stddev = variance.sqrt();
    let is_blank_or_frozen = luma_stddev < 0.015 || distinct_buckets < 4;

    if is_blank_or_frozen {
        return Err(format!(
            "PNG {} looks blank or frozen (stddev={luma_stddev:.4}, buckets={distinct_buckets})",
            path.display(),
        ));
    }
    if expect_dark && mean_luma > 0.55 {
        return Err(format!(
            "dark theme PNG {} unexpectedly bright (mean_luma={mean_luma:.3})",
            path.display()
        ));
    }
    if !expect_dark && mean_luma < 0.45 {
        return Err(format!(
            "light theme PNG {} unexpectedly dark (mean_luma={mean_luma:.3})",
            path.display()
        ));
    }

    Ok(ImageAudit {
        width,
        height,
        mean_luma,
        luma_stddev,
        distinct_rgb_buckets: distinct_buckets,
        is_blank_or_frozen,
    })
}

/// Computes perceptual RGB RMSE and changed-pixel percentage between two same-sized PNG files.
pub fn diff_png_files(before: &Path, after: &Path) -> Result<ImageDiff, String> {
    let img_a = image::open(before)
        .map_err(|e| format!("open {}: {e}", before.display()))?
        .to_rgb8();
    let img_b = image::open(after)
        .map_err(|e| format!("open {}: {e}", after.display()))?
        .to_rgb8();
    if img_a.dimensions() != img_b.dimensions() {
        return Err(format!(
            "dimension mismatch: {:?} vs {:?}",
            img_a.dimensions(),
            img_b.dimensions()
        ));
    }
    let (width, height) = img_a.dimensions();
    let total = u64::from(width) * u64::from(height);
    let mut sq_err_sum = 0_u64;
    let mut changed = 0_u64;

    for (pa, pb) in img_a
        .as_raw()
        .as_chunks::<3>()
        .0
        .iter()
        .zip(img_b.as_raw().as_chunks::<3>().0.iter())
    {
        let dr = u64::from(pa[0].abs_diff(pb[0]));
        let dg = u64::from(pa[1].abs_diff(pb[1]));
        let db = u64::from(pa[2].abs_diff(pb[2]));
        let dist_sq = dr * dr + dg * dg + db * db;
        if dist_sq > 12 {
            changed += 1;
        }
        sq_err_sum += dist_sq;
    }

    #[allow(clippy::cast_precision_loss)]
    let denom = total.max(1) as f64;
    #[allow(clippy::cast_precision_loss)]
    let changed_percent = (changed as f64 / denom) * 100.0;
    #[allow(clippy::cast_precision_loss)]
    let rmse = ((sq_err_sum as f64) / (3.0 * denom)).sqrt();

    Ok(ImageDiff {
        width,
        height,
        changed_pixels: changed,
        changed_percent,
        rmse,
    })
}
