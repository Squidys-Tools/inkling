//! Atomic `<library>/inbox/` capture queue and browser-extension failure ledger.

use inkling_core::{new_id, now_millis};
use inkling_protocol::CaptureIntentPayloadV1;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read as _};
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
    let mut name = String::with_capacity(id.len() + 9);
    name.push_str(&id);
    name.push_str(".json");
    let final_path = inbox_dir.join(&name);
    name.push_str(".tmp");
    let tmp = inbox_dir.join(&name);
    let bytes = serde_json::to_vec(payload)?;
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, &final_path)?;
    Ok(final_path)
}

fn is_regular_non_symlink(file_type: fs::FileType) -> bool {
    file_type.is_file() && !file_type.is_symlink()
}

/// Drains all valid `*.json` capture drops from `inbox_dir`, removing processed files.
///
/// Oversized or malformed JSON files are removed and skipped without aborting the drain.
///
/// # Errors
/// Returns [`InboxError`] on fatal directory read failure.
pub fn drain_inbox(inbox_dir: &Path) -> Result<Vec<CaptureIntentPayloadV1>, InboxError> {
    let entries = match fs::read_dir(inbox_dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(InboxError::Io(err)),
    };

    let mut files: Vec<(PathBuf, u64)> = Vec::new();
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        if !is_drainable_inbox_file_name(&file_name) {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !is_regular_non_symlink(file_type) {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !is_regular_non_symlink(meta.file_type()) {
            continue;
        }
        if meta.len() > MAX_INBOX_FILE_BYTES {
            let _ = fs::remove_file(&path);
            continue;
        }
        files.push((path, meta.len()));
    }
    files.sort_unstable_by(|a, b| a.0.cmp(&b.0));

    let mut payloads = Vec::with_capacity(files.len());
    for (path, byte_len) in &files {
        let Some(raw) = read_bounded_inbox_file(path, *byte_len) else {
            continue;
        };
        if let Ok(payload) = serde_json::from_slice::<CaptureIntentPayloadV1>(&raw) {
            payloads.push(payload);
        }
    }
    Ok(payloads)
}

fn read_bounded_inbox_file(path: &Path, expected_len: u64) -> Option<Vec<u8>> {
    let sym_meta = fs::symlink_metadata(path).ok()?;
    if !is_regular_non_symlink(sym_meta.file_type()) {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let open_meta = file.metadata().ok()?;
    if !open_meta.is_file() {
        return None;
    }
    let initial_cap = usize::try_from(expected_len.min(MAX_INBOX_FILE_BYTES))
        .unwrap_or(0)
        .saturating_add(1);
    let mut raw = Vec::with_capacity(initial_cap);
    let read_ok = file
        .take(MAX_INBOX_FILE_BYTES + 1)
        .read_to_end(&mut raw)
        .is_ok();
    let _ = fs::remove_file(path);
    if !read_ok || u64::try_from(raw.len()).unwrap_or(u64::MAX) > MAX_INBOX_FILE_BYTES {
        return None;
    }
    Some(raw)
}

#[must_use]
fn is_drainable_inbox_file_name(file_name: &OsStr) -> bool {
    let Some(name) = file_name.to_str() else {
        return false;
    };
    if name.starts_with('.') {
        return false;
    }
    Path::new(file_name)
        .extension()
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
    fn drains_multiple_drops_in_sorted_filename_order() {
        let dir = tempdir().expect("tempdir");
        for (file, text) in [
            ("03-third.json", "third"),
            ("01-first.json", "first"),
            ("02-second.json", "second"),
        ] {
            let payload =
                CaptureIntentPayloadV1::Note(inkling_protocol::capture::TextNoteCapturePayloadV1 {
                    version: 1,
                    text: text.to_owned(),
                });
            let bytes = serde_json::to_vec(&payload).expect("ser");
            fs::write(dir.path().join(file), bytes).expect("write");
        }

        let drained = drain_inbox(dir.path()).expect("drain");
        let texts: Vec<&str> = drained
            .iter()
            .map(|p| match p {
                CaptureIntentPayloadV1::Note(n) => n.text.as_str(),
                other => panic!("unexpected payload: {other:?}"),
            })
            .collect();
        assert_eq!(texts, vec!["first", "second", "third"]);
    }

    #[test]
    fn drains_large_valid_payload_and_skips_empty_json_file() {
        let dir = tempdir().expect("tempdir");
        fs::write(dir.path().join("0-empty.json"), b"").expect("write empty");
        let big_text = "x".repeat(64 * 1024);
        let payload =
            CaptureIntentPayloadV1::Note(inkling_protocol::capture::TextNoteCapturePayloadV1 {
                version: 1,
                text: big_text.clone(),
            });
        let _ = write_inbox_drop(dir.path(), &payload).expect("write large");

        let drained = drain_inbox(dir.path()).expect("drain");
        assert_eq!(drained.len(), 1);
        match &drained[0] {
            CaptureIntentPayloadV1::Note(note) => assert_eq!(note.text, big_text),
            other => panic!("unexpected payload: {other:?}"),
        }
        assert!(!dir.path().join("0-empty.json").exists());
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
        let json_subdir = dir.path().join("nested.json");
        fs::create_dir_all(&json_subdir).expect("mkdir json subdir");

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
            &json_subdir,
        ] {
            assert!(p.exists(), "expected {} to remain untouched", p.display());
        }

        let missing = dir.path().join("does-not-exist");
        assert_eq!(drain_inbox(&missing).expect("missing dir").len(), 0);
    }

    #[test]
    fn drain_inbox_skips_oversized_and_malformed_json_without_aborting() {
        let dir = tempdir().expect("tempdir");
        let first_payload =
            CaptureIntentPayloadV1::Note(inkling_protocol::capture::TextNoteCapturePayloadV1 {
                version: 1,
                text: "First valid note".to_owned(),
            });
        let second_payload =
            CaptureIntentPayloadV1::Note(inkling_protocol::capture::TextNoteCapturePayloadV1 {
                version: 1,
                text: "Second valid note".to_owned(),
            });

        let first_path = write_inbox_drop(dir.path(), &first_payload).expect("write first");
        let oversized_path = dir.path().join("oversized.json");
        let oversized_len = usize::try_from(MAX_INBOX_FILE_BYTES).expect("fits") + 64;
        fs::write(&oversized_path, vec![b' '; oversized_len]).expect("write oversized");
        let malformed_path = dir.path().join("malformed.json");
        fs::write(&malformed_path, b"{not valid json").expect("write malformed");
        let second_path = write_inbox_drop(dir.path(), &second_payload).expect("write second");

        let drained = drain_inbox(dir.path()).expect("drain");
        assert_eq!(drained.len(), 2);
        assert!(!first_path.exists());
        assert!(!oversized_path.exists());
        assert!(!malformed_path.exists());
        assert!(!second_path.exists());
        assert_eq!(drain_inbox(dir.path()).expect("second drain").len(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn drain_inbox_skips_symlinks_without_reading_or_deleting_targets() {
        let inbox = tempdir().expect("inbox");
        let outside = tempdir().expect("outside");

        let external_payload =
            CaptureIntentPayloadV1::Note(inkling_protocol::capture::TextNoteCapturePayloadV1 {
                version: 1,
                text: "External file should never be drained".to_owned(),
            });
        let external_file = outside.path().join("secret.json");
        fs::write(
            &external_file,
            serde_json::to_vec(&external_payload).expect("ser"),
        )
        .expect("write external");

        let link_path = inbox.path().join("linked.json");
        std::os::unix::fs::symlink(&external_file, &link_path).expect("symlink");

        let drained = drain_inbox(inbox.path()).expect("drain");
        assert_eq!(drained.len(), 0);
        assert!(link_path.symlink_metadata().is_ok());
        assert!(external_file.exists());
    }
}
