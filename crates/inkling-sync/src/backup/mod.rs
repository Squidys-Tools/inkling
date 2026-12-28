//! Portable directory export and import with duplicate skipping and manifest validation.

use crate::SyncError;
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_db::entities::{item, space};
use inkling_protocol::{ExportReport, ImportReport};
use sea_orm::{ActiveModelTrait, EntityTrait, QuerySelect, Set};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};

/// Maximum manifest JSON size accepted during library import (64 MiB).
pub const MAX_IMPORT_MANIFEST_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum combined items + spaces accepted in a single import manifest.
pub const MAX_IMPORT_ENTRIES: usize = 50_000;
/// Maximum number of entries permitted inside an imported ZIP archive.
pub const MAX_ZIP_ENTRIES: usize = 10_000;
/// Maximum cumulative uncompressed bytes permitted across a ZIP archive (512 MiB).
pub const MAX_ZIP_UNCOMPRESSED_BYTES: u64 = 512 * 1024 * 1024;
/// Maximum uncompressed-to-compressed ratio permitted for large ZIP entries.
pub const MAX_ZIP_DECOMPRESSION_RATIO: u64 = 100;
const MIN_ZIP_RATIO_CHECK_BYTES: u64 = 64 * 1024;
const ZIP_EOCD_SIG: [u8; 4] = [0x50, 0x4B, 0x05, 0x06];
const ZIP_CDFH_SIG: [u8; 4] = [0x50, 0x4B, 0x01, 0x02];

mod zip_guard;
pub use zip_guard::{ZipArchiveSummary, validate_archive_entry_path, validate_zip_import_bytes};

#[derive(Debug, Serialize, Deserialize)]
struct ExportManifest {
    version: u32,
    items: Vec<ExportedItem>,
    spaces: Vec<ExportedSpace>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ExportedItem {
    id: String,
    kind: String,
    title: Option<String>,
    description: Option<String>,
    body: String,
    body_format: String,
    note: String,
    source_url: Option<String>,
    source_label: Option<String>,
    local_asset_path: Option<String>,
    thumbnail_path: Option<String>,
    ocr_text: String,
    metadata: String,
    created_at: i64,
    updated_at: i64,
    archived: i32,
    favorite: i32,
}

#[derive(Debug, Serialize, Deserialize)]
struct ExportedSpace {
    id: String,
    name: String,
    color: String,
    query: String,
    kind: String,
    position: i64,
    created_at: i64,
    updated_at: i64,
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

fn write_manifest_file(destination: &Path, manifest: &ExportManifest) -> Result<u64, SyncError> {
    let manifest_file = fs::File::create(destination.join("manifest.json"))?;
    let mut writer = CountingWriter::new(io::BufWriter::new(manifest_file));
    serde_json::to_writer_pretty(&mut writer, manifest)?;
    writer.flush()?;
    Ok(writer.bytes_written)
}

fn ensure_no_symlink_components_under(root: &Path, relative: &str) -> Result<PathBuf, SyncError> {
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

fn read_manifest_file(export_directory: &Path) -> Result<ExportManifest, SyncError> {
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

fn validate_manifest_safety(manifest: &ExportManifest) -> Result<(), SyncError> {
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

async fn load_existing_item_ids(
    db: &LibraryDb,
    incoming: usize,
) -> Result<HashSet<String>, SyncError> {
    let existing: Vec<String> = item::Entity::find()
        .select_only()
        .column(item::Column::Id)
        .into_tuple::<String>()
        .all(db.conn())
        .await?;
    let mut set = HashSet::with_capacity(existing.len().saturating_add(incoming));
    set.extend(existing);
    Ok(set)
}

async fn load_existing_space_ids(
    db: &LibraryDb,
    incoming: usize,
) -> Result<HashSet<String>, SyncError> {
    let existing: Vec<String> = space::Entity::find()
        .select_only()
        .column(space::Column::Id)
        .into_tuple::<String>()
        .all(db.conn())
        .await?;
    let mut set = HashSet::with_capacity(existing.len().saturating_add(incoming));
    set.extend(existing);
    Ok(set)
}

#[must_use]
fn normalize_space_color_str(raw: &str) -> &'static str {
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

fn normalize_space_color(raw: &str) -> String {
    normalize_space_color_str(raw).to_owned()
}

fn sort_exported_spaces(spaces: &mut [ExportedSpace]) {
    spaces.sort_unstable_by(|a, b| {
        a.position
            .cmp(&b.position)
            .then_with(|| a.created_at.cmp(&b.created_at))
            .then_with(|| a.id.cmp(&b.id))
    });
}

fn copy_export_asset(
    paths: &LibraryPaths,
    destination: &Path,
    rel: &str,
    created_dirs: &mut HashSet<PathBuf>,
) -> Result<Option<u64>, SyncError> {
    let safe_rel = validate_archive_entry_path(rel)?;
    let checked_src = ensure_no_symlink_components_under(paths.root(), &safe_rel)?;
    let Ok(src) = paths.resolve_existing_asset(&safe_rel) else {
        tracing::warn!(asset = %rel, "skipping missing asset during export");
        return Ok(None);
    };
    if !checked_src.is_file() || !src.is_file() {
        tracing::warn!(asset = %rel, "skipping missing asset during export");
        return Ok(None);
    }
    let dst = ensure_no_symlink_components_under(destination, &safe_rel)?;
    if let Some(parent) = dst.parent()
        && !created_dirs.contains(parent)
    {
        fs::create_dir_all(parent)?;
        created_dirs.insert(parent.to_path_buf());
    }
    match fs::copy(&src, &dst) {
        Ok(copied) => Ok(Some(copied)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            tracing::warn!(asset = %rel, "skipping missing asset during export");
            Ok(None)
        }
        Err(err) => Err(SyncError::Io(err)),
    }
}

/// Exports the full library (items, spaces, and contained asset files) into `destination`.
/// Missing on-disk asset files are skipped with a warning rather than aborting export.
pub async fn export_library(
    db: &LibraryDb,
    paths: &LibraryPaths,
    destination: &Path,
) -> Result<ExportReport, SyncError> {
    fs::create_dir_all(destination)?;
    let items = item::Entity::find().all(db.conn()).await?;
    let spaces = space::Entity::find().all(db.conn()).await?;

    let mut archived_items = 0u64;
    let mut asset_files = 0u64;
    let mut skipped_assets = 0u64;
    let mut assets_bytes = 0u64;
    let mut copied_assets = HashSet::with_capacity(items.len());
    let mut created_dirs = HashSet::with_capacity(8);

    let mut exported_items = Vec::with_capacity(items.len());
    for row in items {
        if row.archived != 0 {
            archived_items += 1;
        }
        for rel in [
            row.local_asset_path.as_deref(),
            row.thumbnail_path.as_deref(),
        ]
        .into_iter()
        .flatten()
        .filter(|path| !path.trim().is_empty())
        {
            if copied_assets.contains(rel) {
                continue;
            }
            copied_assets.insert(rel.to_owned());
            if let Some(copied) = copy_export_asset(paths, destination, rel, &mut created_dirs)? {
                asset_files += 1;
                assets_bytes += copied;
            } else {
                skipped_assets += 1;
            }
        }
        exported_items.push(ExportedItem {
            id: row.id,
            kind: row.kind,
            title: row.title,
            description: row.description,
            body: row.body,
            body_format: row.body_format,
            note: row.note,
            source_url: row.source_url,
            source_label: row.source_label,
            local_asset_path: row.local_asset_path,
            thumbnail_path: row.thumbnail_path,
            ocr_text: row.ocr_text,
            metadata: row.metadata,
            created_at: row.created_at,
            updated_at: row.updated_at,
            archived: row.archived,
            favorite: row.favorite,
        });
    }

    let mut exported_spaces = Vec::with_capacity(spaces.len());
    for s in spaces {
        exported_spaces.push(ExportedSpace {
            id: s.id,
            name: s.name,
            color: normalize_space_color(&s.color),
            query: s.query,
            kind: s.kind,
            position: s.position,
            created_at: s.created_at,
            updated_at: s.updated_at,
        });
    }
    sort_exported_spaces(&mut exported_spaces);

    let manifest = ExportManifest {
        version: 1,
        items: exported_items,
        spaces: exported_spaces,
    };
    let database_bytes = write_manifest_file(destination, &manifest)?;

    Ok(ExportReport {
        directory: destination.to_string_lossy().into_owned(),
        items: u64::try_from(manifest.items.len()).unwrap_or(0),
        archived_items,
        spaces: u64::try_from(manifest.spaces.len()).unwrap_or(0),
        asset_files,
        skipped_assets,
        database_bytes,
        assets_bytes,
    })
}

/// Imports a portable export directory into `db`, skipping duplicate items and spaces.
pub async fn import_library(
    db: &LibraryDb,
    export_directory: &Path,
) -> Result<ImportReport, SyncError> {
    let mut manifest = read_manifest_file(export_directory)?;
    validate_manifest_safety(&manifest)?;
    sort_exported_spaces(&mut manifest.spaces);

    let mut seen_item_ids = load_existing_item_ids(db, manifest.items.len()).await?;
    let mut seen_space_ids = load_existing_space_ids(db, manifest.spaces.len()).await?;

    let mut imported_items = 0u64;
    let mut skipped_duplicate_items = 0u64;
    let mut imported_spaces = 0u64;
    let mut skipped_duplicate_spaces = 0u64;

    for row in manifest.items {
        if seen_item_ids.contains(&row.id) {
            skipped_duplicate_items += 1;
            continue;
        }
        seen_item_ids.insert(row.id.clone());
        item::ActiveModel {
            id: Set(row.id),
            kind: Set(row.kind),
            title: Set(row.title),
            description: Set(row.description),
            body: Set(row.body),
            body_format: Set(row.body_format),
            note: Set(row.note),
            source_url: Set(row.source_url),
            source_label: Set(row.source_label),
            local_asset_path: Set(row.local_asset_path),
            thumbnail_path: Set(row.thumbnail_path),
            ocr_text: Set(row.ocr_text),
            metadata: Set(row.metadata),
            created_at: Set(row.created_at),
            updated_at: Set(row.updated_at),
            archived: Set(row.archived),
            favorite: Set(row.favorite),
        }
        .insert(db.conn())
        .await?;
        imported_items += 1;
    }

    for sp in manifest.spaces {
        if seen_space_ids.contains(&sp.id) {
            skipped_duplicate_spaces += 1;
            continue;
        }
        seen_space_ids.insert(sp.id.clone());
        space::ActiveModel {
            id: Set(sp.id),
            name: Set(sp.name),
            color: Set(normalize_space_color(&sp.color)),
            query: Set(sp.query),
            kind: Set(sp.kind),
            position: Set(sp.position),
            created_at: Set(sp.created_at),
            updated_at: Set(sp.updated_at),
        }
        .insert(db.conn())
        .await?;
        imported_spaces += 1;
    }

    Ok(ImportReport {
        imported_items,
        skipped_duplicate_items,
        imported_spaces,
        skipped_duplicate_spaces,
        asset_files: 0,
        unverified_asset_files: 0,
    })
}

#[cfg(test)]
mod tests;
