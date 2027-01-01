//! Scheduled update controller split into feed client, streaming downloader, and URL guardrails.

mod apply;
mod client;
mod download;
mod url_guard;

#[cfg(test)]
mod tests;

pub use client::{DEFAULT_CHECK_INTERVAL, DEFAULT_DL_BASE, DEFAULT_GITHUB_REPO, UpdateController};
pub use url_guard::validate_update_url;

use download::PROGRESS_REPORT_STEP_BYTES;

#[cfg(test)]
use crate::model::{ReleaseInfo, UpdateError};
#[cfg(test)]
use std::path::PathBuf;
#[cfg(test)]
pub(crate) use url_guard::hex_lower;
#[cfg(test)]
use url_guard::{pick_newer_release, should_emit_download_progress, validate_sha256_hex};
