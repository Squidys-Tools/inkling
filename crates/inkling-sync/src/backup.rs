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
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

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

fn read_manifest_file(export_directory: &Path) -> Result<ExportManifest, SyncError> {
    let manifest_file = fs::File::open(export_directory.join("manifest.json"))?;
    let reader = io::BufReader::new(manifest_file);
    Ok(serde_json::from_reader(reader)?)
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
    let Ok(src) = paths.resolve_existing_asset(rel) else {
        tracing::warn!(asset = %rel, "skipping missing asset during export");
        return Ok(None);
    };
    if !src.is_file() {
        tracing::warn!(asset = %rel, "skipping missing asset during export");
        return Ok(None);
    }
    let dst = destination.join(rel);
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
}
