//! Atomic `<library>/inbox/` capture queue and browser-extension failure ledger.

use inkling_core::{new_id, now_millis};
use inkling_protocol::CaptureIntentPayloadV1;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use thiserror::Error;

/// Maximum inbox capture JSON file size (2 MiB).
pub const MAX_INBOX_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// Maximum failure reports retained in memory for UI toast delivery.
pub const MAX_FAILURE_HISTORY: usize = 64;

#[derive(Debug, Error)]
pub enum InboxError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionFailureRecord {
    pub id: String,
    pub url: String,
    pub reason: String,
    pub detail: Option<String>,
    pub timestamp_ms: i64,
}

/// Writes a capture payload atomically (`*.tmp` -> `*.json`) into `inbox_dir`.
///
/// # Errors
/// Returns [`InboxError`] if directory creation or atomic rename fails.
pub fn write_inbox_drop(
    inbox_dir: &Path,
    payload: &CaptureIntentPayloadV1,
) -> Result<PathBuf, InboxError> {
    fs::create_dir_all(inbox_dir)?;
    let id = new_id();
    let tmp = inbox_dir.join(format!("{id}.json.tmp"));
    let final_path = inbox_dir.join(format!("{id}.json"));
    let bytes = serde_json::to_vec(payload)?;
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, &final_path)?;
    Ok(final_path)
}

/// Drains all valid `*.json` capture drops from `inbox_dir`, removing processed files.
///
/// # Errors
/// Returns [`InboxError`] on fatal directory read failure.
pub fn drain_inbox(inbox_dir: &Path) -> Result<Vec<CaptureIntentPayloadV1>, InboxError> {
    if !inbox_dir.exists() {
        return Ok(Vec::new());
    }
    let mut files: Vec<PathBuf> = fs::read_dir(inbox_dir)?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_drainable_inbox_file(path))
        .collect();
    files.sort();

    let mut payloads = Vec::new();
    for path in files {
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.len() > MAX_INBOX_FILE_BYTES {
            let _ = fs::remove_file(&path);
            continue;
        }
        let Ok(raw) = fs::read(&path) else {
            continue;
        };
        let _ = fs::remove_file(&path);
        if let Ok(payload) = serde_json::from_slice::<CaptureIntentPayloadV1>(&raw) {
            payloads.push(payload);
        }
    }
    Ok(payloads)
}

fn is_drainable_inbox_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.starts_with('.') {
        return false;
    }
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
}

/// Bounded in-memory queue of recent browser-extension capture failures.
#[derive(Debug, Clone, Default)]
pub struct ExtensionFailureLedger {
    inner: Arc<Mutex<VecDeque<ExtensionFailureRecord>>>,
}

impl ExtensionFailureLedger {
    pub fn record(&self, url: String, reason: String, detail: Option<String>) {
        let entry = ExtensionFailureRecord {
            id: new_id(),
            url,
            reason,
            detail,
            timestamp_ms: now_millis(),
        };
        if let Ok(mut guard) = self.inner.lock() {
            if guard.len() >= MAX_FAILURE_HISTORY {
                let _ = guard.pop_front();
            }
            guard.push_back(entry);
        }
    }

    #[must_use]
    pub fn drain_all(&self) -> Vec<ExtensionFailureRecord> {
        self.inner
            .lock()
            .map_or_else(|_| Vec::new(), |mut g| g.drain(..).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn writes_and_drains_atomic_inbox_drops() {
        let dir = tempdir().expect("tempdir");
        let payload =
            CaptureIntentPayloadV1::Note(inkling_protocol::capture::TextNoteCapturePayloadV1 {
                version: 1,
                text: "Quick capture from extension".to_owned(),
            });
        let path = write_inbox_drop(dir.path(), &payload).expect("write");
        assert!(path.exists());

        let drained = drain_inbox(dir.path()).expect("drain");
        assert_eq!(drained.len(), 1);
        assert!(!path.exists());
        assert_eq!(drain_inbox(dir.path()).expect("second drain").len(), 0);
    }

    #[test]
    fn failure_ledger_caps_history_and_drains() {
        let ledger = ExtensionFailureLedger::default();
        for i in 0..80 {
            ledger.record(
                format!("https://example.com/{i}"),
                "offline".to_owned(),
                None,
            );
        }
        let drained = ledger.drain_all();
        assert_eq!(drained.len(), MAX_FAILURE_HISTORY);
        assert_eq!(ledger.drain_all().len(), 0);
    }

    #[test]
    fn drain_inbox_ignores_dotfiles_partial_tmp_and_non_json_files() {
        let dir = tempdir().expect("tempdir");
        let ds_store = dir.path().join(".DS_Store");
        let hidden_json = dir.path().join(".hidden.json");
        let apple_double = dir.path().join("._capture.json");
        let partial_tmp = dir.path().join("in-flight.json.tmp");
        let raw_tmp = dir.path().join("partial.tmp");
        let text_file = dir.path().join("readme.txt");

        for p in [
            &ds_store,
            &hidden_json,
            &apple_double,
            &partial_tmp,
            &raw_tmp,
            &text_file,
        ] {
            fs::write(p, b"keep-me").expect("write fixture");
        }

        let payload =
            CaptureIntentPayloadV1::Note(inkling_protocol::capture::TextNoteCapturePayloadV1 {
                version: 1,
                text: "Valid capture".to_owned(),
            });
        let valid_path = write_inbox_drop(dir.path(), &payload).expect("write drop");

        let drained = drain_inbox(dir.path()).expect("drain");
        assert_eq!(drained.len(), 1);
        assert!(!valid_path.exists());

        // Non-drop entries must remain untouched on disk.
        for p in [
            &ds_store,
            &hidden_json,
            &apple_double,
            &partial_tmp,
            &raw_tmp,
            &text_file,
        ] {
            assert!(p.exists(), "expected {} to remain untouched", p.display());
        }
    }
}
