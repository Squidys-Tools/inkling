//! Bringing items and Spaces in, from an export or an earlier library.

use super::assets::{copy_assets_off_thread, recorded_assets};
use super::manifest::{
    ExportManifest, ExportedColor, ExportedMember, normalize_space_color, read_manifest_file,
    sort_exported_spaces, validate_manifest_safety,
};
use crate::SyncError;
use crate::earlier::{EARLIER_DATABASE, read_earlier_library, restore_link_kinds};
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_db::entities::{item, space, space_exclusion, space_item};
use inkling_protocol::ImportReport;
use sea_orm::{ActiveModelTrait, EntityTrait, QuerySelect, Set};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

const NOT_AN_EXPORT: &str = "that folder is not an inkling export";

/// Restores an export folder or earlier Inkling library into `db`.
///
/// Supports exports made by this app, exports from the earlier desktop app, and the
/// earlier app's library folder. Existing items are preserved apart from missing files.
pub async fn import_library(
    db: &LibraryDb,
    paths: &LibraryPaths,
    export_directory: &Path,
) -> Result<ImportReport, SyncError> {
    let earlier_database = export_directory.join(EARLIER_DATABASE);
    let manifest = match read_manifest_file(export_directory) {
        Ok(value) if value.get("format").is_none() => {
            let manifest: ExportManifest = serde_json::from_value(value)?;
            validate_manifest_safety(&manifest)?;
            manifest
        }
        Ok(_) if is_regular_file(&earlier_database) => {
            read_earlier_library(paths, &earlier_database).await?
        }
        Err(SyncError::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
            if !is_regular_file(&earlier_database) {
                return Err(SyncError::InvalidArchive(NOT_AN_EXPORT.to_owned()));
            }
            read_earlier_library(paths, &earlier_database).await?
        }
        Ok(_) => return Err(SyncError::InvalidArchive(NOT_AN_EXPORT.to_owned())),
        Err(error) => return Err(error),
    };
    let report = apply(
        db,
        paths,
        &export_directory.join("assets"),
        manifest,
        |_| true,
    )
    .await?;
    // A backup made by an earlier release can hold posts and videos as plain articles.
    restore_link_kinds(db).await?;
    Ok(report)
}

fn is_regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file())
}

/// How many items go in between two calls to a restore's `progress`.
const PROGRESS_EVERY: u64 = 50;

/// Adds what `manifest` holds and `db` lacks. An item's files are in place before its
/// row, so a card never appears without them, and running again finishes a run that
/// was cut short. `progress` hears how many items are in and may stop the run.
pub(crate) async fn apply(
    db: &LibraryDb,
    paths: &LibraryPaths,
    source_assets: &Path,
    mut manifest: ExportManifest,
    mut progress: impl FnMut(u64) -> bool + Send,
) -> Result<ImportReport, SyncError> {
    sort_exported_spaces(&mut manifest.spaces);
    // Newest first, so the cards a person sees first arrive first.
    manifest
        .items
        .sort_unstable_by_key(|row| std::cmp::Reverse(row.updated_at));

    let mut report = ImportReport {
        imported_items: 0,
        skipped_duplicate_items: 0,
        imported_spaces: 0,
        skipped_duplicate_spaces: 0,
        asset_files: 0,
        unverified_asset_files: 0,
    };
    let mut item_ids: HashSet<String> = item::Entity::find()
        .select_only()
        .column(item::Column::Id)
        .into_tuple::<String>()
        .all(db.conn())
        .await?
        .into_iter()
        .collect();
    let mut colors: HashMap<String, Vec<ExportedColor>> = HashMap::new();
    for row in std::mem::take(&mut manifest.colors) {
        colors.entry(row.item_id.clone()).or_default().push(row);
    }
    let mut unfinished: HashMap<String, Vec<&'static str>> = HashMap::new();
    for (item_id, kind) in std::mem::take(&mut manifest.unfinished) {
        unfinished.entry(item_id).or_default().push(kind);
    }

    for row in std::mem::take(&mut manifest.items) {
        if paths.item_assets_dir(&row.id).is_err() {
            tracing::warn!(item_id = %row.id, "skipping an item with an unusable id");
            continue;
        }
        let copied = copy_assets_off_thread(
            source_assets.to_path_buf(),
            paths.assets_dir(),
            row.id.clone(),
            recorded_assets(&row)?,
        )
        .await?;
        report.asset_files += copied.files;
        if !item_ids.insert(row.id.clone()) {
            report.skipped_duplicate_items += 1;
            continue;
        }
        let id = row.id.clone();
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
        report.imported_items += 1;
        // With its item, so a run that is stopped leaves no card without them.
        for color in colors.remove(&id).unwrap_or_default() {
            db.upsert_item_color(&id, &color.family, color.coverage)
                .await?;
        }
        for kind in unfinished.remove(&id).unwrap_or_default() {
            db.enqueue_job(&id, kind, 3).await?;
        }
        if report.imported_items.is_multiple_of(PROGRESS_EVERY) && !progress(report.imported_items)
        {
            return Ok(report);
        }
    }

    add_spaces(db, manifest, &item_ids, &mut report).await?;
    progress(report.imported_items);
    Ok(report)
}

/// Adds the manifest's Spaces, and puts what belongs in them.
async fn add_spaces(
    db: &LibraryDb,
    manifest: ExportManifest,
    item_ids: &HashSet<String>,
    report: &mut ImportReport,
) -> Result<(), SyncError> {
    // A Space takes its items when it is new, or when it is here but empty, which is
    // how a restore by 0.2.0 or 0.2.1 left every one.
    let existing = space::Entity::find().all(db.conn()).await?;
    let next_position = existing.iter().map(|s| s.position + 1).max().unwrap_or(0);
    let mut space_ids: HashSet<String> = existing.into_iter().map(|s| s.id).collect();
    let filled: HashSet<String> = space_item::Entity::find()
        .all(db.conn())
        .await?
        .into_iter()
        .map(|row| row.space_id)
        .collect();
    let mut fillable: HashSet<String> = space_ids.difference(&filled).cloned().collect();

    for sp in manifest.spaces {
        if !space_ids.insert(sp.id.clone()) {
            report.skipped_duplicate_spaces += 1;
            continue;
        }
        fillable.insert(sp.id.clone());
        space::ActiveModel {
            id: Set(sp.id),
            name: Set(sp.name),
            color: Set(normalize_space_color(&sp.color)),
            query: Set(sp.query),
            kind: Set(sp.kind),
            // Restored Spaces go after the ones already here, keeping their own order.
            position: Set(next_position + sp.position.max(0)),
            created_at: Set(sp.created_at),
            updated_at: Set(sp.updated_at),
        }
        .insert(db.conn())
        .await?;
        report.imported_spaces += 1;
    }

    let belongs =
        |row: &ExportedMember| fillable.contains(&row.space_id) && item_ids.contains(&row.item_id);
    for row in manifest.space_items.into_iter().filter(&belongs) {
        space_item::Entity::insert(space_item::ActiveModel {
            space_id: Set(row.space_id),
            item_id: Set(row.item_id),
            added_at: Set(row.at),
        })
        .on_conflict_do_nothing()
        .exec(db.conn())
        .await?;
    }
    for row in manifest.space_exclusions.into_iter().filter(&belongs) {
        space_exclusion::Entity::insert(space_exclusion::ActiveModel {
            space_id: Set(row.space_id),
            item_id: Set(row.item_id),
            excluded_at: Set(row.at),
        })
        .on_conflict_do_nothing()
        .exec(db.conn())
        .await?;
    }
    Ok(())
}
