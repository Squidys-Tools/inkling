//! Portable library directory export.

use super::manifest::{
    ExportManifest, ExportedItem, ExportedSpace, ensure_no_symlink_components_under,
    normalize_space_color, sort_exported_spaces, write_manifest_file,
};
use super::zip_guard::validate_archive_entry_path;
use crate::SyncError;
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_db::entities::{item, space};
use inkling_protocol::ExportReport;
use sea_orm::EntityTrait;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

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
