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
use std::path::{Component, Path, PathBuf};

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

/// Verified metadata summary for an imported ZIP archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipArchiveSummary {
    pub entry_count: usize,
    pub total_compressed_bytes: u64,
    pub total_uncompressed_bytes: u64,
}

#[must_use]
fn has_windows_drive_prefix(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Validates an archive or manifest relative path against zip-slip traversal (`..`),
/// absolute paths, Windows drive prefixes, backslashes, and NUL bytes.
pub fn validate_archive_entry_path(raw: &str) -> Result<String, SyncError> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(SyncError::UnsafePath(raw.to_owned()));
    }
    let forward = raw.replace('\\', "/");
    if forward.starts_with('/') || has_windows_drive_prefix(&forward) {
        return Err(SyncError::UnsafePath(raw.to_owned()));
    }
    let mut normalized = PathBuf::new();
    for component in Path::new(&forward).components() {
        match component {
            Component::Normal(part) => normalized.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(SyncError::UnsafePath(raw.to_owned()));
            }
        }
    }
    let out = normalized.to_string_lossy().replace('\\', "/");
    if out.is_empty() {
        return Err(SyncError::UnsafePath(raw.to_owned()));
    }
    Ok(out)
}

fn find_zip_eocd(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 22 {
        return None;
    }
    let min_offset = bytes.len().saturating_sub(22 + usize::from(u16::MAX));
    let mut pos = bytes.len() - 22;
    loop {
        if bytes.get(pos..pos + 4) == Some(&ZIP_EOCD_SIG) {
            return Some(pos);
        }
        if pos == min_offset {
            return None;
        }
        pos -= 1;
    }
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Result<u16, SyncError> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| SyncError::InvalidArchive("truncated zip header".to_owned()))?;
    let arr: [u8; 2] = slice
        .try_into()
        .map_err(|_| SyncError::InvalidArchive("truncated zip header".to_owned()))?;
    Ok(u16::from_le_bytes(arr))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Result<u32, SyncError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| SyncError::InvalidArchive("truncated zip header".to_owned()))?;
    let arr: [u8; 4] = slice
        .try_into()
        .map_err(|_| SyncError::InvalidArchive("truncated zip header".to_owned()))?;
    Ok(u32::from_le_bytes(arr))
}

/// Validates a ZIP archive's Central Directory against entry-count caps, total uncompressed
/// size limits, decompression-bomb ratios, and zip-slip path traversal before extraction.
pub fn validate_zip_import_bytes(bytes: &[u8]) -> Result<ZipArchiveSummary, SyncError> {
    validate_zip_import_bytes_with_limits(
        bytes,
        MAX_ZIP_ENTRIES,
        MAX_ZIP_UNCOMPRESSED_BYTES,
        MAX_ZIP_DECOMPRESSION_RATIO,
    )
}

fn validate_zip_import_bytes_with_limits(
    bytes: &[u8],
    max_entries: usize,
    max_total_uncompressed: u64,
    max_ratio: u64,
) -> Result<ZipArchiveSummary, SyncError> {
    let eocd_pos = find_zip_eocd(bytes)
        .ok_or_else(|| SyncError::InvalidArchive("missing zip central directory".to_owned()))?;
    let entry_count = usize::from(read_u16_le(bytes, eocd_pos + 10)?);
    if entry_count > max_entries {
        return Err(SyncError::ImportLimitExceeded(format!(
            "zip entry count {entry_count} exceeds limit of {max_entries}"
        )));
    }
    let cd_size = usize::try_from(read_u32_le(bytes, eocd_pos + 12)?)
        .map_err(|_| SyncError::InvalidArchive("central directory size overflow".to_owned()))?;
    let cd_offset = usize::try_from(read_u32_le(bytes, eocd_pos + 16)?)
        .map_err(|_| SyncError::InvalidArchive("central directory offset overflow".to_owned()))?;
    let cd_end = cd_offset
        .checked_add(cd_size)
        .ok_or_else(|| SyncError::InvalidArchive("central directory range overflow".to_owned()))?;
    if cd_end > eocd_pos {
        return Err(SyncError::InvalidArchive(
            "central directory extends past EOCD".to_owned(),
        ));
    }

    let mut pos = cd_offset;
    let mut total_compressed = 0_u64;
    let mut total_uncompressed = 0_u64;
    for _ in 0..entry_count {
        if bytes.get(pos..pos + 4) != Some(&ZIP_CDFH_SIG) {
            return Err(SyncError::InvalidArchive(
                "invalid central directory file header signature".to_owned(),
            ));
        }
        let compressed = u64::from(read_u32_le(bytes, pos + 20)?);
        let uncompressed = u64::from(read_u32_le(bytes, pos + 24)?);
        let name_len = usize::from(read_u16_le(bytes, pos + 28)?);
        let extra_len = usize::from(read_u16_le(bytes, pos + 30)?);
        let comment_len = usize::from(read_u16_le(bytes, pos + 32)?);

        let name_start = pos + 46;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or_else(|| SyncError::InvalidArchive("zip entry name overflow".to_owned()))?;
        let name_bytes = bytes
            .get(name_start..name_end)
            .ok_or_else(|| SyncError::InvalidArchive("truncated zip entry name".to_owned()))?;
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| SyncError::UnsafePath("non-utf8 zip entry name".to_owned()))?;
        let _ = validate_archive_entry_path(name)?;

        if uncompressed >= MIN_ZIP_RATIO_CHECK_BYTES
            && (compressed == 0 || uncompressed / compressed > max_ratio)
        {
            return Err(SyncError::ImportLimitExceeded(format!(
                "zip entry `{name}` decompression ratio exceeds {max_ratio}:1"
            )));
        }
        total_compressed = total_compressed.saturating_add(compressed);
        total_uncompressed = total_uncompressed
            .checked_add(uncompressed)
            .ok_or_else(|| {
                SyncError::ImportLimitExceeded("zip total uncompressed size overflow".to_owned())
            })?;
        if total_uncompressed > max_total_uncompressed {
            return Err(SyncError::ImportLimitExceeded(format!(
                "zip uncompressed bytes {total_uncompressed} exceed limit of {max_total_uncompressed}"
            )));
        }

        pos = name_end
            .checked_add(extra_len)
            .and_then(|p| p.checked_add(comment_len))
            .ok_or_else(|| SyncError::InvalidArchive("zip header offset overflow".to_owned()))?;
    }

    Ok(ZipArchiveSummary {
        entry_count,
        total_compressed_bytes: total_compressed,
        total_uncompressed_bytes: total_uncompressed,
    })
}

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
mod tests {
    use super::*;
    use inkling_protocol::SpaceColor;
    use inkling_protocol::rpc::{CreateNoteInput, CreateSpaceInput, UpdateItemInput};
    use tempfile::tempdir;

    #[test]
    fn normalizes_space_colors_without_intermediate_lowercase_allocations() {
        assert_eq!(normalize_space_color_str("  ORANGE "), "orange");
        assert_eq!(normalize_space_color_str("Green"), "green");
        assert_eq!(normalize_space_color_str("pInK"), "pink");
        assert_eq!(normalize_space_color_str("PURPLE"), "purple");
        assert_eq!(normalize_space_color_str("yellow"), "yellow");
        assert_eq!(normalize_space_color_str("unknown"), "blue");
        assert_eq!(normalize_space_color_str(""), "blue");
    }

    #[tokio::test]
    async fn exports_empty_library_and_skips_missing_asset_files_without_aborting() {
        let src_dir = tempdir().expect("src");
        let empty_export = tempdir().expect("empty_export");
        let missing_export = tempdir().expect("missing_export");
        let paths = LibraryPaths::new(src_dir.path());
        paths.ensure_dirs().expect("dirs");

        let db = LibraryDb::open_in_memory().await.expect("db");
        let empty_report = export_library(&db, &paths, empty_export.path())
            .await
            .expect("empty export");
        assert_eq!(empty_report.items, 0);
        assert_eq!(empty_report.spaces, 0);
        assert_eq!(empty_report.asset_files, 0);
        assert_eq!(empty_report.skipped_assets, 0);
        let manifest_meta = fs::metadata(empty_export.path().join("manifest.json")).expect("meta");
        assert_eq!(empty_report.database_bytes, manifest_meta.len());

        let created = db
            .create_note(CreateNoteInput {
                title: Some("With Missing Asset".to_owned()),
                body: "still exports".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("create note");
        let _ = db
            .update_item(UpdateItemInput {
                id: created.detail.id,
                title: None,
                description: None,
                body: None,
                body_format: None,
                note: None,
                source_url: None,
                source_label: None,
                local_asset_path: Some("assets/items/nonexistent/missing.png".to_owned()),
                thumbnail_path: Some(String::new()),
                metadata: None,
                metadata_patch: None,
            })
            .await
            .expect("update item");

        let report = export_library(&db, &paths, missing_export.path())
            .await
            .expect("export with missing asset");
        assert_eq!(report.items, 1);
        assert_eq!(report.asset_files, 0);
        assert_eq!(report.skipped_assets, 1);
    }

    #[tokio::test]
    async fn preserves_space_order_and_colors_across_export_import_round_trip() {
        let src_dir = tempdir().expect("src");
        let export_dir = tempdir().expect("export");
        let paths = LibraryPaths::new(src_dir.path());
        paths.ensure_dirs().expect("dirs");

        let src_db = LibraryDb::open_in_memory().await.expect("src db");
        let first = src_db
            .create_space(CreateSpaceInput {
                name: "Reading".to_owned(),
                color: Some(SpaceColor::Orange),
                query: None,
                kind: None,
            })
            .await
            .expect("first space");
        let second = src_db
            .create_space(CreateSpaceInput {
                name: "Design".to_owned(),
                color: Some(SpaceColor::Purple),
                query: None,
                kind: None,
            })
            .await
            .expect("second space");
        let third = src_db
            .create_space(CreateSpaceInput {
                name: "Recipes".to_owned(),
                color: Some(SpaceColor::Green),
                query: None,
                kind: None,
            })
            .await
            .expect("third space");

        // Reorder so final order is Recipes (Green), Design (Purple), Reading (Orange).
        let _ = src_db
            .swap_spaces(&first.id, &third.id)
            .await
            .expect("swap spaces");
        let expected_before = src_db.list_spaces().await.expect("list src");
        assert_eq!(expected_before.len(), 3);
        assert_eq!(expected_before[0].id, third.id);
        assert_eq!(expected_before[1].id, second.id);
        assert_eq!(expected_before[2].id, first.id);

        let exp = export_library(&src_db, &paths, export_dir.path())
            .await
            .expect("export");
        assert_eq!(exp.spaces, 3);

        let dst_db = LibraryDb::open_in_memory().await.expect("dst db");
        let imp = import_library(&dst_db, export_dir.path())
            .await
            .expect("import");
        assert_eq!(imp.imported_spaces, 3);
        assert_eq!(imp.skipped_duplicate_spaces, 0);

        let restored = dst_db.list_spaces().await.expect("list dst");
        let restored_summary: Vec<(&str, SpaceColor, i64)> = restored
            .iter()
            .map(|s| (s.name.as_str(), s.color, s.position))
            .collect();
        let expected_summary: Vec<(&str, SpaceColor, i64)> = expected_before
            .iter()
            .map(|s| (s.name.as_str(), s.color, s.position))
            .collect();
        assert_eq!(restored_summary, expected_summary);

        let second_imp = import_library(&dst_db, export_dir.path())
            .await
            .expect("re-import");
        assert_eq!(second_imp.imported_spaces, 0);
        assert_eq!(second_imp.skipped_duplicate_spaces, 3);
    }

    #[tokio::test]
    async fn streams_manifest_bytes_accurately_and_exports_shared_asset_dir() {
        let src_dir = tempdir().expect("src");
        let export_dir = tempdir().expect("export");
        let paths = LibraryPaths::new(src_dir.path());
        paths.ensure_dirs().expect("dirs");

        let asset_dir = src_dir.path().join("assets").join("shared");
        fs::create_dir_all(&asset_dir).expect("asset dir");
        fs::write(asset_dir.join("a.bin"), b"payload-a").expect("write a");
        fs::write(asset_dir.join("b.bin"), b"payload-b-longer").expect("write b");

        let db = LibraryDb::open_in_memory().await.expect("db");
        let note = db
            .create_note(CreateNoteInput {
                title: Some("Asset Note".to_owned()),
                body: "with two files".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");
        let _ = db
            .update_item(UpdateItemInput {
                id: note.detail.id,
                title: None,
                description: None,
                body: None,
                body_format: None,
                note: None,
                source_url: None,
                source_label: None,
                local_asset_path: Some("assets/shared/a.bin".to_owned()),
                thumbnail_path: Some("assets/shared/b.bin".to_owned()),
                metadata: None,
                metadata_patch: None,
            })
            .await
            .expect("update");

        let report = export_library(&db, &paths, export_dir.path())
            .await
            .expect("export");
        assert_eq!(report.asset_files, 2);
        assert_eq!(report.assets_bytes, 9 + 16);
        let on_disk = fs::metadata(export_dir.path().join("manifest.json"))
            .expect("manifest meta")
            .len();
        assert_eq!(report.database_bytes, on_disk);
        assert!(export_dir.path().join("assets/shared/a.bin").exists());
        assert!(export_dir.path().join("assets/shared/b.bin").exists());
    }

    #[tokio::test]
    async fn import_deduplicates_duplicate_entries_within_single_manifest() {
        let export_dir = tempdir().expect("export");
        let manifest = ExportManifest {
            version: 1,
            items: vec![
                ExportedItem {
                    id: "item-dup".to_owned(),
                    kind: "note".to_owned(),
                    title: Some("First".to_owned()),
                    description: None,
                    body: "one".to_owned(),
                    body_format: "plain".to_owned(),
                    note: String::new(),
                    source_url: None,
                    source_label: None,
                    local_asset_path: None,
                    thumbnail_path: None,
                    ocr_text: String::new(),
                    metadata: "{}".to_owned(),
                    created_at: 100,
                    updated_at: 100,
                    archived: 0,
                    favorite: 0,
                },
                ExportedItem {
                    id: "item-dup".to_owned(),
                    kind: "note".to_owned(),
                    title: Some("Second".to_owned()),
                    description: None,
                    body: "two".to_owned(),
                    body_format: "plain".to_owned(),
                    note: String::new(),
                    source_url: None,
                    source_label: None,
                    local_asset_path: None,
                    thumbnail_path: None,
                    ocr_text: String::new(),
                    metadata: "{}".to_owned(),
                    created_at: 101,
                    updated_at: 101,
                    archived: 0,
                    favorite: 0,
                },
            ],
            spaces: Vec::new(),
        };
        let _ = write_manifest_file(export_dir.path(), &manifest).expect("write manifest");

        let db = LibraryDb::open_in_memory().await.expect("db");
        let report = import_library(&db, export_dir.path())
            .await
            .expect("import");
        assert_eq!(report.imported_items, 1);
        assert_eq!(report.skipped_duplicate_items, 1);
    }

    fn build_synthetic_zip(entries: &[(&str, u32, u32)]) -> Vec<u8> {
        let mut cd = Vec::new();
        for &(name, compressed, uncompressed) in entries {
            let name_bytes = name.as_bytes();
            cd.extend_from_slice(&ZIP_CDFH_SIG);
            cd.extend_from_slice(&[0u8; 16]);
            cd.extend_from_slice(&compressed.to_le_bytes());
            cd.extend_from_slice(&uncompressed.to_le_bytes());
            let name_len = u16::try_from(name_bytes.len()).expect("short name");
            cd.extend_from_slice(&name_len.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&[0u8; 12]);
            cd.extend_from_slice(name_bytes);
        }
        let cd_size = u32::try_from(cd.len()).expect("cd size");
        let count = u16::try_from(entries.len()).expect("entry count");
        let mut out = cd;
        out.extend_from_slice(&ZIP_EOCD_SIG);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[tokio::test]
    async fn enforces_zip_ratio_entry_limit_and_zip_slip_rejection_on_import() {
        let valid_zip = build_synthetic_zip(&[
            ("manifest.json", 512, 1024),
            ("assets/items/1/photo.png", 4096, 8192),
        ]);
        let summary = validate_zip_import_bytes(&valid_zip).expect("valid zip");
        assert_eq!(summary.entry_count, 2);
        assert_eq!(summary.total_uncompressed_bytes, 9216);

        let bomb_zip = build_synthetic_zip(&[("assets/bomb.bin", 100, 50_000_000)]);
        assert!(matches!(
            validate_zip_import_bytes(&bomb_zip),
            Err(SyncError::ImportLimitExceeded(_))
        ));

        let slip_zip = build_synthetic_zip(&[("../escape.txt", 10, 10)]);
        assert!(matches!(
            validate_zip_import_bytes(&slip_zip),
            Err(SyncError::UnsafePath(_))
        ));

        let abs_zip = build_synthetic_zip(&[("/etc/passwd", 10, 10)]);
        assert!(matches!(
            validate_zip_import_bytes(&abs_zip),
            Err(SyncError::UnsafePath(_))
        ));

        assert!(matches!(
            validate_zip_import_bytes_with_limits(&valid_zip, 1, MAX_ZIP_UNCOMPRESSED_BYTES, 100),
            Err(SyncError::ImportLimitExceeded(_))
        ));

        let export_dir = tempdir().expect("export");
        let malicious = ExportManifest {
            version: 1,
            items: vec![ExportedItem {
                id: "item-slip".to_owned(),
                kind: "note".to_owned(),
                title: Some("Slip".to_owned()),
                description: None,
                body: String::new(),
                body_format: "plain".to_owned(),
                note: String::new(),
                source_url: None,
                source_label: None,
                local_asset_path: Some("../../etc/passwd".to_owned()),
                thumbnail_path: None,
                ocr_text: String::new(),
                metadata: "{}".to_owned(),
                created_at: 1,
                updated_at: 1,
                archived: 0,
                favorite: 0,
            }],
            spaces: Vec::new(),
        };
        let _ = write_manifest_file(export_dir.path(), &malicious).expect("write");
        let db = LibraryDb::open_in_memory().await.expect("db");
        assert!(matches!(
            import_library(&db, export_dir.path()).await,
            Err(SyncError::UnsafePath(_))
        ));
    }

    #[tokio::test]
    async fn rejects_traversal_and_escaping_symlinks_during_export_and_restore() {
        let src_dir = tempdir().expect("src");
        let export_dir = tempdir().expect("export");
        let outside_dir = tempdir().expect("outside");
        let paths = LibraryPaths::new(src_dir.path());
        paths.ensure_dirs().expect("dirs");

        let secret = outside_dir.path().join("secret.txt");
        fs::write(&secret, b"top-secret").expect("secret");

        let db = LibraryDb::open_in_memory().await.expect("db");
        let note = db
            .create_note(CreateNoteInput {
                title: Some("Traversal".to_owned()),
                body: "x".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");
        let _ = db
            .update_item(UpdateItemInput {
                id: note.detail.id.clone(),
                title: None,
                description: None,
                body: None,
                body_format: None,
                note: None,
                source_url: None,
                source_label: None,
                local_asset_path: Some("../outside/secret.txt".to_owned()),
                thumbnail_path: None,
                metadata: None,
                metadata_patch: None,
            })
            .await
            .expect("update traversal");

        assert!(matches!(
            export_library(&db, &paths, export_dir.path()).await,
            Err(SyncError::UnsafePath(_))
        ));

        #[cfg(unix)]
        {
            let link_path = src_dir.path().join("assets").join("leak.txt");
            std::os::unix::fs::symlink(&secret, &link_path).expect("symlink");
            let _ = db
                .update_item(UpdateItemInput {
                    id: note.detail.id,
                    title: None,
                    description: None,
                    body: None,
                    body_format: None,
                    note: None,
                    source_url: None,
                    source_label: None,
                    local_asset_path: Some("assets/leak.txt".to_owned()),
                    thumbnail_path: None,
                    metadata: None,
                    metadata_patch: None,
                })
                .await
                .expect("update symlink");

            assert!(matches!(
                export_library(&db, &paths, export_dir.path()).await,
                Err(SyncError::UnsafePath(_))
            ));
            assert!(matches!(
                validate_restore_asset_path(src_dir.path(), "assets/leak.txt"),
                Err(SyncError::UnsafePath(_))
            ));

            let linked_export = tempdir().expect("linked export");
            std::os::unix::fs::symlink(&secret, linked_export.path().join("manifest.json"))
                .expect("manifest symlink");
            let restore_db = LibraryDb::open_in_memory().await.expect("restore db");
            assert!(matches!(
                import_library(&restore_db, linked_export.path()).await,
                Err(SyncError::UnsafePath(_))
            ));
        }
    }
}
