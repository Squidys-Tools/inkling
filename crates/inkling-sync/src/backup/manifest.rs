//! Backup manifest structures, path safety checks, and normalization helpers.

use super::zip_guard::validate_archive_entry_path;
use crate::SyncError;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};

/// Maximum manifest JSON size accepted during library import (64 MiB).
pub const MAX_IMPORT_MANIFEST_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum combined items + spaces accepted in a single import manifest.
pub const MAX_IMPORT_ENTRIES: usize = 50_000;

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct ExportManifest {
    pub(super) version: u32,
    pub(super) items: Vec<ExportedItem>,
    pub(super) spaces: Vec<ExportedSpace>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct ExportedItem {
    pub(super) id: String,
    pub(super) kind: String,
    pub(super) title: Option<String>,
    pub(super) description: Option<String>,
    pub(super) body: String,
    pub(super) body_format: String,
    pub(super) note: String,
    pub(super) source_url: Option<String>,
    pub(super) source_label: Option<String>,
    pub(super) local_asset_path: Option<String>,
    pub(super) thumbnail_path: Option<String>,
    pub(super) ocr_text: String,
    pub(super) metadata: String,
    pub(super) created_at: i64,
    pub(super) updated_at: i64,
    pub(super) archived: i32,
    pub(super) favorite: i32,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct ExportedSpace {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) color: String,
    pub(super) query: String,
    pub(super) kind: String,
    pub(super) position: i64,
    pub(super) created_at: i64,
    pub(super) updated_at: i64,
}

struct CountingWriter<W> {
    inner: W,
    bytes_written: u64,
}

impl<W> CountingWriter<W> {
    const fn new(inner: W) -> Self {
        Self {
            inner,
            bytes_written: 0,
        }
    }
}

impl<W: io::Write> io::Write for CountingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let written = self.inner.write(buf)?;
        self.bytes_written = self
            .bytes_written
            .saturating_add(u64::try_from(written).unwrap_or(0));
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

pub(super) fn write_manifest_file(
    destination: &Path,
    manifest: &ExportManifest,
) -> Result<u64, SyncError> {
    let manifest_file = fs::File::create(destination.join("manifest.json"))?;
    let mut writer = CountingWriter::new(io::BufWriter::new(manifest_file));
    serde_json::to_writer_pretty(&mut writer, manifest)?;
    writer.flush()?;
    Ok(writer.bytes_written)
}

pub(super) fn ensure_no_symlink_components_under(
    root: &Path,
    relative: &str,
) -> Result<PathBuf, SyncError> {
    let safe_rel = validate_archive_entry_path(relative)?;
    let canonical_root = fs::canonicalize(root)?;
    let mut cursor = root.to_path_buf();
    for part in Path::new(&safe_rel).components() {
        cursor.push(part);
        match fs::symlink_metadata(&cursor) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(SyncError::UnsafePath(format!(
                        "symlink not allowed: {relative}"
                    )));
                }
                let canonical_cursor = fs::canonicalize(&cursor)?;
                if !canonical_cursor.starts_with(&canonical_root) {
                    return Err(SyncError::UnsafePath(format!(
                        "path escapes root: {relative}"
                    )));
                }
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(SyncError::Io(err)),
        }
    }
    Ok(cursor)
}

/// Validates a relative asset path under `library_root` for restore or export,
/// rejecting path traversal and any symlink component escaping `library_root`.
pub fn validate_restore_asset_path(library_root: &Path, rel: &str) -> Result<PathBuf, SyncError> {
    ensure_no_symlink_components_under(library_root, rel)
}

pub(super) fn read_manifest_file(export_directory: &Path) -> Result<ExportManifest, SyncError> {
    let manifest_path = ensure_no_symlink_components_under(export_directory, "manifest.json")?;
    let manifest_file = fs::File::open(manifest_path)?;
    let mut bytes = Vec::new();
    io::BufReader::new(manifest_file)
        .take(MAX_IMPORT_MANIFEST_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_IMPORT_MANIFEST_BYTES {
        return Err(SyncError::ImportLimitExceeded(format!(
            "manifest.json exceeds maximum size of {MAX_IMPORT_MANIFEST_BYTES} bytes"
        )));
    }
    Ok(serde_json::from_slice(&bytes)?)
}

pub(super) fn validate_manifest_safety(manifest: &ExportManifest) -> Result<(), SyncError> {
    let total_entries = manifest.items.len().saturating_add(manifest.spaces.len());
    if total_entries > MAX_IMPORT_ENTRIES {
        return Err(SyncError::ImportLimitExceeded(format!(
            "manifest entry count {total_entries} exceeds limit of {MAX_IMPORT_ENTRIES}"
        )));
    }
    for row in &manifest.items {
        if let Some(rel) = row.local_asset_path.as_deref()
            && !rel.trim().is_empty()
        {
            let _ = validate_archive_entry_path(rel)?;
        }
        if let Some(rel) = row.thumbnail_path.as_deref()
            && !rel.trim().is_empty()
        {
            let _ = validate_archive_entry_path(rel)?;
        }
    }
    Ok(())
}

#[must_use]
pub(super) fn normalize_space_color_str(raw: &str) -> &'static str {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("orange") {
        "orange"
    } else if trimmed.eq_ignore_ascii_case("green") {
        "green"
    } else if trimmed.eq_ignore_ascii_case("pink") {
        "pink"
    } else if trimmed.eq_ignore_ascii_case("purple") {
        "purple"
    } else if trimmed.eq_ignore_ascii_case("yellow") {
        "yellow"
    } else {
        "blue"
    }
}

pub(super) fn normalize_space_color(raw: &str) -> String {
    normalize_space_color_str(raw).to_owned()
}

pub(super) fn sort_exported_spaces(spaces: &mut [ExportedSpace]) {
    spaces.sort_unstable_by(|a, b| {
        a.position
            .cmp(&b.position)
            .then_with(|| a.created_at.cmp(&b.created_at))
            .then_with(|| a.id.cmp(&b.id))
    });
}
