use crate::MAX_JSON_BYTES;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

static WRITE_COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct InboxWriter {
    inbox_directory: PathBuf,
}

impl InboxWriter {
    pub fn new(library_directory: &Path) -> io::Result<Self> {
        let library_metadata = fs::metadata(library_directory)?;
        if !library_metadata.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "the library directory is not a directory",
            ));
        }
        let inbox_directory = library_directory.join("inbox");
        fs::create_dir_all(&inbox_directory)?;
        let inbox_metadata = fs::symlink_metadata(&inbox_directory)?;
        if inbox_metadata.file_type().is_symlink() || !inbox_metadata.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the capture inbox is not a real directory",
            ));
        }
        let real_library = library_directory.canonicalize()?;
        let real_inbox = inbox_directory.canonicalize()?;
        if !real_inbox.starts_with(&real_library) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the capture inbox escapes the library directory",
            ));
        }
        Ok(Self { inbox_directory })
    }

    pub fn write_capture(&self, payload: &Value, source: &str) -> io::Result<String> {
        let received_at = OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        self.write_capture_at(payload, source, &received_at)
    }

    pub fn write_capture_at(
        &self,
        payload: &Value,
        source: &str,
        received_at: &str,
    ) -> io::Result<String> {
        let mut envelope = Map::new();
        envelope.insert("version".to_string(), Value::from(1));
        envelope.insert(
            "receivedAt".to_string(),
            Value::String(received_at.to_string()),
        );
        envelope.insert("source".to_string(), Value::String(source.to_string()));
        envelope.insert("payload".to_string(), payload.clone());
        let bytes = serde_json::to_vec(&Value::Object(envelope))
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        self.write_capture_bytes(&bytes)
    }

    fn write_capture_bytes(&self, bytes: &[u8]) -> io::Result<String> {
        // inkling's importer applies the shared JSON cap to the whole inbox file, envelope included.
        if bytes.len() > MAX_JSON_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the capture envelope exceeds the capture size limit",
            ));
        }
        let hash = capture_file_hash(bytes);
        let final_path = self.inbox_directory.join(format!("{hash}.json"));
        write_atomic(&final_path, bytes, |_| {})?;
        Ok(hash)
    }
}

fn unique_material() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let sequence = WRITE_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{}-{nanos}-{sequence}", std::process::id())
}

fn capture_file_hash(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.update(unique_material().as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push(char::from_digit((byte >> 4) as u32, 16).unwrap());
        hex.push(char::from_digit((byte & 0x0f) as u32, 16).unwrap());
    }
    hex
}

fn write_atomic(
    final_path: &Path,
    bytes: &[u8],
    before_rename: impl FnOnce(&Path),
) -> io::Result<()> {
    let temp_path = final_path.with_file_name(format!(
        "{}.tmp",
        final_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("capture")
    ));
    let result = (|| {
        {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_path)?;
            file.write_all(bytes)?;
            file.sync_all()?;
        }
        before_rename(&temp_path);
        fs::rename(&temp_path, final_path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

pub fn valid_inbox_file_name(name: &str) -> bool {
    let Some(hex) = name.strip_suffix(".json") else {
        return false;
    };
    hex.len() == 64
        && hex
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "inkling-companion-test-{}-{}",
                std::process::id(),
                unique_material()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn shared_payload(name: &str) -> Value {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../packages/contracts/fixtures/inbox")
            .join(name);
        let fixture: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        fixture["payload"].clone()
    }

    #[test]
    fn inbox_write_produces_a_valid_envelope_under_a_compliant_name() {
        let directory = TestDirectory::new();
        let writer = InboxWriter::new(directory.path()).unwrap();
        let payload =
            shared_payload("dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd.json");
        let hash = writer
            .write_capture_at(&payload, "browser extension", "2026-01-02T03:04:05.000Z")
            .unwrap();

        let name = format!("{hash}.json");
        assert!(valid_inbox_file_name(&name));
        let written: Value = serde_json::from_str(
            &fs::read_to_string(directory.path().join("inbox").join(&name)).unwrap(),
        )
        .unwrap();
        assert_eq!(written["version"], 1);
        assert_eq!(written["receivedAt"], "2026-01-02T03:04:05.000Z");
        assert_eq!(written["source"], "browser extension");
        assert_eq!(written["payload"], payload);
        assert_eq!(
            fs::read_dir(directory.path().join("inbox"))
                .unwrap()
                .filter(|entry| entry.as_ref().unwrap().file_type().unwrap().is_file())
                .count(),
            1,
        );
    }

    #[test]
    fn atomic_write_renames_only_a_complete_temp_file() {
        let directory = TestDirectory::new();
        let final_path = directory
            .path()
            .join("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.json");
        write_atomic(&final_path, b"capture", |temp_path| {
            assert!(temp_path.exists());
            assert!(!final_path.exists());
            assert_eq!(fs::read(temp_path).unwrap(), b"capture");
        })
        .unwrap();
        assert_eq!(fs::read(&final_path).unwrap(), b"capture");
        assert!(!final_path
            .with_file_name(
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.json.tmp",
            )
            .exists());
    }

    #[test]
    fn an_envelope_over_the_inbox_size_limit_is_not_written() {
        let directory = TestDirectory::new();
        let writer = InboxWriter::new(directory.path()).unwrap();
        let payload = serde_json::json!({
            "version": 1,
            "kind": "note",
            "text": "x".repeat(MAX_JSON_BYTES),
        });

        let error = writer
            .write_capture(&payload, "browser extension")
            .unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(
            fs::read_dir(directory.path().join("inbox"))
                .unwrap()
                .count(),
            0,
        );
    }

    #[test]
    fn the_wrongly_named_shared_fixture_still_writes_only_a_compliant_name() {
        let directory = TestDirectory::new();
        let writer = InboxWriter::new(directory.path()).unwrap();
        assert!(!valid_inbox_file_name("not-a-capture.json"));
        let payload = shared_payload("not-a-capture.json");
        let hash = writer.write_capture(&payload, "browser extension").unwrap();
        assert!(valid_inbox_file_name(&format!("{hash}.json")));
        let names = fs::read_dir(directory.path().join("inbox"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 1);
        assert!(valid_inbox_file_name(&names[0]));
    }

    #[test]
    fn valid_and_invalid_shared_fixture_names_match_the_inbox_rule() {
        for name in [
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.json",
            "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.json",
            "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc.json",
            "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd.json",
            "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee.json",
            "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff.json",
        ] {
            assert!(valid_inbox_file_name(name), "{name}");
        }
        assert!(!valid_inbox_file_name("not-a-capture.json"));
        assert!(!valid_inbox_file_name(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.json.tmp"
        ));
    }
}
