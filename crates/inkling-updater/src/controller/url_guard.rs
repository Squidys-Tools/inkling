//! HTTPS/loopback URL validation and safe download filename helpers for the updater.

use super::PROGRESS_REPORT_STEP_BYTES;
use crate::github::parse_release_version;
use crate::model::{ReleaseInfo, UpdateError};
use reqwest::Url;
use std::fmt::Write as _;
use std::path::Path;

/// Enforces HTTPS-only update manifest and release download URLs.
///
/// Plaintext HTTP is allowed strictly for explicit loopback hosts (`127.0.0.1`, `localhost`,
/// `[::1]`) when `allow_loopback_http` is enabled (test environments only).
pub fn validate_update_url(raw: &str, allow_loopback_http: bool) -> Result<Url, UpdateError> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).map_err(|_| UpdateError::InsecureUrl(trimmed.to_owned()))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(UpdateError::InsecureUrl(trimmed.to_owned()));
    }
    let Some(host) = parsed.host_str() else {
        return Err(UpdateError::InsecureUrl(trimmed.to_owned()));
    };
    match parsed.scheme() {
        "https" => Ok(parsed),
        "http" if allow_loopback_http && is_loopback_host(host) => Ok(parsed),
        _ => Err(UpdateError::InsecureUrl(trimmed.to_owned())),
    }
}

#[must_use]
fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || host == "[::1]"
        || host == "::1"
}

pub(super) const fn should_emit_download_progress(
    downloaded: u64,
    last_reported: u64,
    total: u64,
) -> bool {
    last_reported == 0
        || downloaded.saturating_sub(last_reported) >= PROGRESS_REPORT_STEP_BYTES
        || (total > 0 && downloaded >= total)
}

pub(super) fn safe_filename(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("inkling-update.bin");
    base.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Picks the release with the higher semantic version between two optional candidates.
#[must_use]
pub(super) fn pick_newer_release(
    first: Option<ReleaseInfo>,
    second: Option<ReleaseInfo>,
) -> Option<ReleaseInfo> {
    match (first, second) {
        (Some(a), Some(b)) => {
            let va = parse_release_version(&a.version).ok();
            let vb = parse_release_version(&b.version).ok();
            match (va, vb) {
                (Some(va), Some(vb)) if vb > va => Some(b),
                _ => Some(a),
            }
        }
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Validates that `raw` is a well-formed 64-character hexadecimal SHA-256 digest
/// (accepting an optional `sha256:` prefix) and returns it lowercased.
pub(super) fn validate_sha256_hex(raw: &str) -> Result<String, UpdateError> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("sha256:")
        .or_else(|| trimmed.strip_prefix("SHA256:"))
        .unwrap_or(trimmed);
    if stripped.len() != 64 || !stripped.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(UpdateError::ChecksumMismatch {
            expected: raw.to_owned(),
            actual: "invalid-sha256-format".to_owned(),
        });
    }
    Ok(stripped.to_ascii_lowercase())
}
