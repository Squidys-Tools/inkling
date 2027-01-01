use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use thiserror::Error;

/// Maximum release artifact size accepted during download (512 MiB).
pub const MAX_ASSET_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("invalid semver version `{0}`: {1}")]
    InvalidVersion(String, #[source] semver::Error),
    #[error("network request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("github releases API returned status {0}")]
    ApiStatus(u16),
    #[error("no matching platform asset found in release {0}")]
    NoMatchingAsset(String),
    #[error("insecure update URL rejected (HTTPS required): {0}")]
    InsecureUrl(String),
    #[error("invalid update manifest: {0}")]
    InvalidManifest(String),
    #[error("checksum mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("asset exceeds maximum allowed size of {MAX_ASSET_BYTES} bytes")]
    AssetTooLarge,
    #[error("download cancelled")]
    Cancelled,
    #[error("This copy of inkling can't update itself. Get the new version from getinkling.dev.")]
    CannotSelfUpdate,
    #[error("The release has no checksum, so the download can't be verified.")]
    Unverified,
    #[error("{0}")]
    Install(String),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Nightly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag_name: String,
    pub notes: String,
    pub published_at: Option<String>,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub expected_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum UpdatePhase {
    Idle,
    Checking,
    UpToDate,
    Available {
        release: ReleaseInfo,
    },
    Downloading {
        release: ReleaseInfo,
        downloaded_bytes: u64,
        total_bytes: u64,
    },
    Ready {
        release: ReleaseInfo,
        staged_path: PathBuf,
        /// Why the last attempt to install this download failed.
        install_error: Option<String>,
    },
    Installing {
        release: ReleaseInfo,
    },
    Error {
        message: String,
        /// Set when a download failed, so it can be retried.
        release: Option<ReleaseInfo>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateState {
    pub current_version: String,
    pub channel: UpdateChannel,
    /// Download new versions unasked and install them as inkling quits.
    pub automatic_updates: bool,
    /// Whether this copy of inkling can replace itself with a download.
    pub can_install: bool,
    /// A version inkling set out to install on an earlier run and is not running now.
    pub missed_install: Option<String>,
    pub phase: UpdatePhase,
}
