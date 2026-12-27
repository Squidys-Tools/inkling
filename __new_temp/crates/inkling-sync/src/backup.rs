//! Portable directory export and import with duplicate skipping and manifest validation.

use crate::SyncError;
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_db::entities::{item, space};
use inkling_protocol::{ExportReport, ImportReport};
use sea_orm::{ActiveModelTrait, EntityTrait, Set};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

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

/// Exports the full library (items, spaces, and contained asset files) into `destination`.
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
        {
            match paths.resolve_existing_asset(rel) {
                Ok(src) => {
                    let dst = destination.join(rel);
                    if let Some(parent) = dst.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    let copied = fs::copy(&src, &dst)?;
                    asset_files += 1;
                    assets_bytes += copied;
                }
                Err(_) => skipped_assets += 1,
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

    let exported_spaces: Vec<ExportedSpace> = spaces
        .into_iter()
        .map(|s| ExportedSpace {
            id: s.id,
            name: s.name,
            color: s.color,
            query: s.query,
            kind: s.kind,
            position: s.position,
            created_at: s.created_at,
            updated_at: s.updated_at,
        })
        .collect();

    let manifest = ExportManifest {
        version: 1,
        items: exported_items,
        spaces: exported_spaces,
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
    fs::write(destination.join("manifest.json"), &manifest_bytes)?;

    Ok(ExportReport {
        directory: destination.to_string_lossy().into_owned(),
        items: u64::try_from(manifest.items.len()).unwrap_or(0),
        archived_items,
        spaces: u64::try_from(manifest.spaces.len()).unwrap_or(0),
        asset_files,
        skipped_assets,
        database_bytes: u64::try_from(manifest_bytes.len()).unwrap_or(0),
        assets_bytes,
    })
}

/// Imports a portable export directory into `db`, skipping duplicate items and spaces.
pub async fn import_library(
    db: &LibraryDb,
    export_directory: &Path,
) -> Result<ImportReport, SyncError> {
    let raw = fs::read(export_directory.join("manifest.json"))?;
    let manifest: ExportManifest = serde_json::from_slice(&raw)?;

    let mut imported_items = 0u64;
    let mut skipped_duplicate_items = 0u64;
    let mut imported_spaces = 0u64;
    let mut skipped_duplicate_spaces = 0u64;

    for row in manifest.items {
        if item::Entity::find_by_id(row.id.clone())
            .one(db.conn())
            .await?
            .is_some()
        {
            skipped_duplicate_items += 1;
            continue;
        }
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
        if space::Entity::find_by_id(sp.id.clone())
            .one(db.conn())
            .await?
            .is_some()
        {
            skipped_duplicate_spaces += 1;
            continue;
        }
        space::ActiveModel {
            id: Set(sp.id),
            name: Set(sp.name),
            color: Set(sp.color),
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
