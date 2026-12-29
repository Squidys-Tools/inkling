//! Writing the library out to a folder of its own.

use super::assets::{Copied, copy_assets_off_thread, recorded_assets};
use super::manifest::{
    ExportManifest, ExportedColor, ExportedItem, ExportedMember, ExportedSpace,
    normalize_space_color, sort_exported_spaces, write_manifest_file,
};
use crate::SyncError;
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_db::entities::{color, item, space, space_exclusion, space_item};
use inkling_protocol::ExportReport;
use sea_orm::EntityTrait;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// `YYYY-MM-DD-HHMMSS` in the person's time, given `Date.getTimezoneOffset()` minutes.
fn folder_stamp(now_millis: i64, timezone_offset_minutes: i32) -> String {
    let seconds = now_millis.div_euclid(1000) - i64::from(timezone_offset_minutes) * 60;
    let (days, time) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Days since 1970-01-01 to a calendar date (Howard Hinnant's `civil_from_days`).
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}-{:02}{:02}{:02}",
        time / 3600,
        time / 60 % 60,
        time % 60
    )
}

/// A folder of its own for each export, so one never overwrites another or mixes
/// with what is already in the folder the person picked.
fn new_export_folder(
    paths: &LibraryPaths,
    destination: &Path,
    timezone_offset_minutes: i32,
) -> Result<PathBuf, SyncError> {
    fs::create_dir_all(destination)?;
    let assets = fs::canonicalize(paths.assets_dir()).unwrap_or_else(|_| paths.assets_dir());
    if fs::canonicalize(destination)?.starts_with(&assets) {
        return Err(SyncError::UnsafePath(
            "choose a folder outside inkling's own asset store".to_owned(),
        ));
    }
    let stamp = folder_stamp(inkling_core::now_millis(), timezone_offset_minutes);
    for attempt in 1..1000 {
        let suffix = if attempt == 1 {
            String::new()
        } else {
            format!("-{attempt}")
        };
        let folder = destination.join(format!("inkling-export-{stamp}{suffix}"));
        match fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(SyncError::Io(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "every export folder name for this moment is taken",
    )))
}

/// Exports the full library (items, Spaces and what they hold, and every item's files)
/// into a new folder inside `destination`. Missing asset files are counted and skipped.
pub async fn export_library(
    db: &LibraryDb,
    paths: &LibraryPaths,
    destination: &Path,
    timezone_offset_minutes: i32,
) -> Result<ExportReport, SyncError> {
    let folder = new_export_folder(paths, destination, timezone_offset_minutes)?;
    let report = write_export(db, paths, &folder).await;
    match &report {
        Ok(report) => {
            let last = LastExport {
                exported_at: inkling_core::now_millis(),
                items: report.items,
            };
            db.set_setting(LAST_EXPORT_KEY, &serde_json::to_string(&last)?)
                .await?;
        }
        // Half a backup must not be mistaken for one.
        Err(_) => {
            let _ = fs::remove_dir_all(&folder);
        }
    }
    report
}

const LAST_EXPORT_KEY: &str = "last_export";

/// When the library was last exported, and how many items that copy held.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastExport {
    pub exported_at: i64,
    pub items: u64,
}

pub async fn last_export(db: &LibraryDb) -> Result<Option<LastExport>, SyncError> {
    Ok(db
        .get_setting(LAST_EXPORT_KEY)
        .await?
        .and_then(|raw| serde_json::from_str(&raw).ok()))
}

async fn write_export(
    db: &LibraryDb,
    paths: &LibraryPaths,
    folder: &Path,
) -> Result<ExportReport, SyncError> {
    let items = item::Entity::find().all(db.conn()).await?;

    let mut archived_items = 0u64;
    let mut copied = Copied::default();
    let mut manifest = ExportManifest {
        version: 1,
        items: Vec::with_capacity(items.len()),
        ..ExportManifest::default()
    };

    for row in items {
        if row.archived != 0 {
            archived_items += 1;
        }
        let exported = ExportedItem {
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
        };
        let recorded = recorded_assets(&exported)?;
        if paths.item_assets_dir(&exported.id).is_ok() {
            copied.add(
                copy_assets_off_thread(
                    paths.assets_dir(),
                    folder.join("assets"),
                    exported.id.clone(),
                    recorded,
                )
                .await?,
            );
        } else {
            copied.skipped += 1;
        }
        manifest.items.push(exported);
    }

    add_spaces(db, &mut manifest).await?;

    let database_bytes = write_manifest_file(folder, &manifest)?;

    Ok(ExportReport {
        directory: folder.to_string_lossy().into_owned(),
        items: u64::try_from(manifest.items.len()).unwrap_or(0),
        archived_items,
        spaces: u64::try_from(manifest.spaces.len()).unwrap_or(0),
        asset_files: copied.files,
        skipped_assets: copied.skipped,
        database_bytes,
        assets_bytes: copied.bytes,
    })
}

/// Adds the Spaces, what each holds or keeps out, and the colours found in pictures.
async fn add_spaces(db: &LibraryDb, manifest: &mut ExportManifest) -> Result<(), SyncError> {
    let spaces = space::Entity::find().all(db.conn()).await?;
    for s in spaces {
        manifest.spaces.push(ExportedSpace {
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
    sort_exported_spaces(&mut manifest.spaces);

    manifest.space_items = space_item::Entity::find()
        .all(db.conn())
        .await?
        .into_iter()
        .map(|row| ExportedMember {
            space_id: row.space_id,
            item_id: row.item_id,
            at: row.added_at,
        })
        .collect();
    manifest.space_exclusions = space_exclusion::Entity::find()
        .all(db.conn())
        .await?
        .into_iter()
        .map(|row| ExportedMember {
            space_id: row.space_id,
            item_id: row.item_id,
            at: row.excluded_at,
        })
        .collect();
    manifest.colors = color::Entity::find()
        .all(db.conn())
        .await?
        .into_iter()
        .map(|row| ExportedColor {
            item_id: row.item_id,
            family: row.family,
            coverage: row.coverage,
        })
        .collect();
    Ok(())
}
