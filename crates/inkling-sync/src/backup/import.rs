//! Portable library directory import with duplicate skipping.

use super::manifest::{
    normalize_space_color, read_manifest_file, sort_exported_spaces, validate_manifest_safety,
};
use crate::SyncError;
use inkling_db::LibraryDb;
use inkling_db::entities::{item, space};
use inkling_protocol::ImportReport;
use sea_orm::{ActiveModelTrait, EntityTrait, QuerySelect, Set};
use std::collections::HashSet;
use std::path::Path;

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
