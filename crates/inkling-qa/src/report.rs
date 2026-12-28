//! Human-readable Markdown and warm-editorial HTML visual QA dossier generators.

use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::audit::ImageAudit;
use crate::scenarios::SuiteReport;

/// Record of one headless PNG snapshot included in a visual QA dossier.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotEntry {
    pub scene: String,
    pub file_name: String,
    pub theme: String,
    pub audit: ImageAudit,
}

/// Renders a crisp Markdown QA report summarizing scenarios, timings, audits, and snapshots.
#[must_use]
pub fn render_markdown_dossier(suite: &SuiteReport, snapshots: &[SnapshotEntry]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Inkling QA Dossier\n");
    let _ = writeln!(
        out,
        "**Result:** {} passed, {} failed ({} total scenarios)\n",
        suite.passed,
        suite.failed,
        suite.scenarios.len()
    );
    let _ = writeln!(out, "## End-to-End Scenarios\n");
    let _ = writeln!(
        out,
        "| Scenario | Status | Duration | Checked Keys | Peer Pairs | Errors | Details |"
    );
    let _ = writeln!(out, "| --- | --- | ---: | ---: | ---: | ---: | --- |");
    for sc in &suite.scenarios {
        let status = if sc.passed { "PASS" } else { "FAIL" };
        let _ = writeln!(
            out,
            "| `{}` | {} | {} ms | {} | {} | {} | {} |",
            sc.name,
            status,
            sc.duration_ms,
            sc.audit.checked_keys,
            sc.audit.checked_pairs,
            sc.audit.error_count(),
            sc.details
        );
    }

    if !snapshots.is_empty() {
        let _ = writeln!(out, "\n## Headless Visual Snapshots\n");
        let _ = writeln!(
            out,
            "| Scene | Theme | Resolution | Mean Luma | Stddev | Color Buckets | File |"
        );
        let _ = writeln!(out, "| --- | --- | --- | ---: | ---: | ---: | --- |");
        for snap in snapshots {
            let _ = writeln!(
                out,
                "| `{}` | {} | {}×{} | {:.3} | {:.3} | {} | `{}` |",
                snap.scene,
                snap.theme,
                snap.audit.width,
                snap.audit.height,
                snap.audit.mean_luma,
                snap.audit.luma_stddev,
                snap.audit.distinct_rgb_buckets,
                snap.file_name
            );
        }
    }

    out
}

/// Writes both `report.md` and a warm-editorial `report.html` visual gallery into `out_dir`.
pub fn write_dossier(
    out_dir: &Path,
    suite: &SuiteReport,
    snapshots: &[SnapshotEntry],
) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("mkdir {}: {e}", out_dir.display()))?;
    let md = render_markdown_dossier(suite, snapshots);
    std::fs::write(out_dir.join("report.md"), md).map_err(|e| format!("write report.md: {e}"))?;

    let mut html = String::from(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Inkling QA Dossier</title>
<style>
body{margin:0;padding:32px;background:#0a0a09;color:#e5ddd2;font-family:-apple-system,BlinkMacSystemFont,sans-serif;line-height:1.5}
h1,h2{color:#f0e9df;font-weight:600;letter-spacing:-0.01em}
.summary{display:flex;gap:12px;margin:16px 0 28px}
.pill{padding:6px 12px;border-radius:999px;background:#161412;border:1px solid #262221;font-size:13px}
.pass{color:#a5c3b1;border-color:#7fa08d}
.fail{color:#d07055;border-color:#d07055}
table{width:100%;border-collapse:collapse;background:#161412;border:1px solid #262221;border-radius:12px;overflow:hidden;margin-bottom:32px}
th,td{padding:10px 14px;text-align:left;border-bottom:1px solid #262221;font-size:13px}
th{color:#8d867c;font-size:11px;text-transform:uppercase;letter-spacing:0.06em}
.gallery{display:grid;grid-template-columns:repeat(auto-fill,minmax(420px,1fr));gap:18px}
.shot{background:#161412;border:1px solid #262221;border-radius:14px;overflow:hidden}
.shot img{width:100%;display:block;border-bottom:1px solid #262221}
.shot .meta{padding:12px 14px;font-size:12px;color:#8d867c;display:flex;justify-content:space-between}
.shot .meta strong{color:#f0e9df}
</style></head><body><h1>Inkling Visual QA Dossier</h1>"#,
    );
    let _ = write!(
        html,
        r#"<div class="summary"><span class="pill pass">{} Passed</span><span class="pill {}">{} Failed</span><span class="pill">{} Visual Snapshots</span></div>"#,
        suite.passed,
        if suite.failed == 0 { "pass" } else { "fail" },
        suite.failed,
        snapshots.len()
    );
    html.push_str("<h2>End-to-End Scenarios</h2><table><thead><tr><th>Scenario</th><th>Status</th><th>Time</th><th>Checks</th><th>Details</th></tr></thead><tbody>");
    for sc in &suite.scenarios {
        let cls = if sc.passed { "pass" } else { "fail" };
        let label = if sc.passed { "PASS" } else { "FAIL" };
        let _ = write!(
            html,
            "<tr><td><code>{}</code></td><td class=\"{cls}\">{label}</td><td>{} ms</td><td>{} keys / {} pairs</td><td>{}</td></tr>",
            sc.name, sc.duration_ms, sc.audit.checked_keys, sc.audit.checked_pairs, sc.details
        );
    }
    html.push_str("</tbody></table>");

    if !snapshots.is_empty() {
        html.push_str("<h2>Visual Gallery</h2><div class=\"gallery\">");
        for snap in snapshots {
            let _ = write!(
                html,
                "<div class=\"shot\"><img src=\"{}\" alt=\"{}\"><div class=\"meta\"><strong>{}</strong><span>{} · {}×{} · luma {:.2}</span></div></div>",
                snap.file_name,
                snap.scene,
                snap.scene,
                snap.theme,
                snap.audit.width,
                snap.audit.height,
                snap.audit.mean_luma
            );
        }
        html.push_str("</div>");
    }
    html.push_str("</body></html>");

    std::fs::write(out_dir.join("report.html"), html)
        .map_err(|e| format!("write report.html: {e}"))?;
    Ok(())
}
