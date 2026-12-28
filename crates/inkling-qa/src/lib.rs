//! 100% pure-Rust Agent QA Framework for Inkling's Anomaly Rune desktop client.

#![forbid(unsafe_code)]

pub mod audit;
pub mod driver;
pub mod fixtures;
pub mod mcp;
pub mod report;
pub mod scenarios;

pub use audit::{
    AuditFinding, AuditReport, ImageAudit, ImageDiff, Severity, audit_png_file, audit_runtime,
    audit_runtime_with_peers, diff_png_files,
};
pub use driver::{QaDriver, QaError, SnapOptions};
pub use fixtures::{FixtureKind, QaWorkspace};
pub use report::{SnapshotEntry, render_markdown_dossier, write_dossier};
pub use scenarios::{ScenarioResult, SuiteReport, run_full_suite};
