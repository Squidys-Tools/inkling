//! Portable directory export and import with duplicate skipping and manifest validation.

use crate::SyncError;
use crate::earlier::{EARLIER_DATABASE, read_earlier_library};
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_db::entities::{color, item, space, space_exclusion, space_item};
use inkling_protocol::{ExportReport, ImportReport};
use sea_orm::{ActiveModelTrait, EntityTrait, QuerySelect, Set};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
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

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct ExportManifest {
    pub(crate) version: u32,
    pub(crate) items: Vec<ExportedItem>,
    pub(crate) spaces: Vec<ExportedSpace>,
    /// Which items each Space holds. Exports made by 0.2.0 and 0.2.1 lack these three.
    #[serde(default)]
    pub(crate) space_items: Vec<ExportedMember>,
    #[serde(default)]
    pub(crate) space_exclusions: Vec<ExportedMember>,
    #[serde(default)]
    pub(crate) colors: Vec<ExportedColor>,
    /// `(item_id, job kind)` of work an earlier inkling had not finished.
    #[serde(skip)]
    pub(crate) unfinished: Vec<(String, &'static str)>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct ExportedItem {
    pub(crate) id: String,
    pub(crate) kind: String,
    pub(crate) title: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) body: String,
    pub(crate) body_format: String,
    pub(crate) note: String,
    pub(crate) source_url: Option<String>,
    pub(crate) source_label: Option<String>,
    pub(crate) local_asset_path: Option<String>,
    pub(crate) thumbnail_path: Option<String>,
    pub(crate) ocr_text: String,
    pub(crate) metadata: String,
    pub(crate) created_at: i64,
    pub(crate) updated_at: i64,
    pub(crate) archived: i32,
    pub(crate) favorite: i32,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct ExportedSpace {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) color: String,
    pub(crate) query: String,
    pub(crate) kind: String,
    pub(crate) position: i64,
    pub(crate) created_at: i64,
    pub(crate) updated_at: i64,
}

/// An item in a Space, or one kept out of a Smart Space.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct ExportedMember {
    pub(crate) space_id: String,
    pub(crate) item_id: String,
    pub(crate) at: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct ExportedColor {
    pub(crate) item_id: String,
    pub(crate) family: String,
    pub(crate) coverage: f64,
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

/// The part of a recorded asset path below `assets/`. Nothing else in a library is an asset.
fn below_assets(recorded: &str) -> Result<String, SyncError> {
    validate_archive_entry_path(recorded)?
        .strip_prefix("assets/")
        .map(ToOwned::to_owned)
        .ok_or_else(|| SyncError::UnsafePath(recorded.to_owned()))
}

#[derive(Debug, Default, Clone, Copy)]
struct Copied {
    files: u64,
    bytes: u64,
    skipped: u64,
}

impl Copied {
    fn add(&mut self, other: Self) {
        self.files += other.files;
        self.bytes += other.bytes;
        self.skipped += other.skipped;
    }
}

/// Copies one file unless the destination already has it. Only a full disk stops the
/// run; any other unreadable file is counted and left behind.
fn copy_missing_file(source: &Path, destination: &Path) -> Result<Copied, SyncError> {
    let mut copied = Copied::default();
    if fs::symlink_metadata(destination).is_ok() {
        return Ok(copied);
    }
    let outcome = (|| {
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        // A copy cut short must not look like the file, so it lands under its name whole.
        let mut partial = destination.as_os_str().to_owned();
        partial.push(".inkling-part");
        let bytes = fs::copy(source, &partial)
            .and_then(|bytes| fs::rename(&partial, destination).map(|()| bytes));
        if bytes.is_err() {
            let _ = fs::remove_file(&partial);
        }
        bytes
    })();
    match outcome {
        Ok(bytes) => {
            copied.files = 1;
            copied.bytes = bytes;
        }
        Err(error) if error.kind() == io::ErrorKind::StorageFull => return Err(error.into()),
        Err(error) => {
            tracing::warn!(file = %source.display(), %error, "asset file was not copied");
            copied.skipped = 1;
        }
    }
    Ok(copied)
}

/// Copies every regular file under `source`, never following a symbolic link.
fn copy_tree(source: &Path, destination: &Path) -> Result<Copied, SyncError> {
    let mut copied = Copied::default();
    let Ok(entries) = fs::read_dir(source) else {
        return Ok(copied);
    };
    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = destination.join(entry.file_name());
        if kind.is_dir() {
            copied.add(copy_tree(&entry.path(), &target)?);
        } else if kind.is_file() {
            copied.add(copy_missing_file(&entry.path(), &target)?);
        } else {
            tracing::warn!(file = %entry.path().display(), "skipping a link among the assets");
            copied.skipped += 1;
        }
    }
    Ok(copied)
}

/// Copies an item's whole `assets/items/<id>/` folder, plus any file it records
/// elsewhere under `assets/`, from one assets folder to another.
fn copy_item_assets(
    from: &Path,
    to: &Path,
    id: &str,
    recorded: &[String],
) -> Result<Copied, SyncError> {
    let mut copied = Copied::default();
    fs::create_dir_all(to)?;
    let folder = format!("items/{id}");
    if from.is_dir() {
        let source = ensure_no_symlink_components_under(from, &folder)?;
        if source.is_dir() {
            let target = ensure_no_symlink_components_under(to, &folder)?;
            copied.add(copy_tree(&source, &target)?);
        }
    }
    for rel in recorded {
        let target = ensure_no_symlink_components_under(to, rel)?;
        if target.is_file() {
            continue;
        }
        let source = from
            .is_dir()
            .then(|| ensure_no_symlink_components_under(from, rel))
            .transpose()?;
        match source.filter(|path| path.is_file()) {
            Some(source) => copied.add(copy_missing_file(&source, &target)?),
            None => {
                tracing::warn!(asset = %rel, "a recorded asset file is missing");
                copied.skipped += 1;
            }
        }
    }
    Ok(copied)
}

fn recorded_assets(row: &ExportedItem) -> Result<Vec<String>, SyncError> {
    let mut recorded: Vec<String> = [&row.local_asset_path, &row.thumbnail_path]
        .into_iter()
        .flatten()
        .filter(|path| !path.trim().is_empty())
        .map(|path| below_assets(path))
        .collect::<Result<_, _>>()?;
    recorded.dedup();
    Ok(recorded)
}

async fn copy_assets_off_thread(
    from: PathBuf,
    to: PathBuf,
    id: String,
    recorded: Vec<String>,
) -> Result<Copied, SyncError> {
    tokio::task::spawn_blocking(move || copy_item_assets(&from, &to, &id, &recorded))
        .await
        .map_err(io::Error::other)?
}

fn read_manifest_file(export_directory: &Path) -> Result<serde_json::Value, SyncError> {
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
        recorded_assets(row)?;
    }
    Ok(())
}

#[must_use]
pub(crate) fn normalize_space_color_str(raw: &str) -> &'static str {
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
    let spaces = space::Entity::find().all(db.conn()).await?;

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

const NOT_AN_EXPORT: &str = "that folder is not an inkling export";

/// Restores an export folder into `db`: one made by this app, one made by the earlier
/// desktop app, or that app's own library folder. Items already here are left as they
/// are, apart from any of their files that are missing.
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
    apply(db, paths, &export_directory.join("assets"), manifest, |_| true).await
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

    let mut item_ids: HashSet<String> = item::Entity::find()
        .select_only()
        .column(item::Column::Id)
        .into_tuple::<String>()
        .all(db.conn())
        .await?
        .into_iter()
        .collect();
    let mut report = ImportReport {
        imported_items: 0,
        skipped_duplicate_items: 0,
        imported_spaces: 0,
        skipped_duplicate_spaces: 0,
        asset_files: 0,
        unverified_asset_files: 0,
    };
    let mut colors: HashMap<String, Vec<ExportedColor>> = HashMap::new();
    for row in manifest.colors {
        colors.entry(row.item_id.clone()).or_default().push(row);
    }
    let mut unfinished: HashMap<String, Vec<&'static str>> = HashMap::new();
    for (item_id, kind) in manifest.unfinished {
        unfinished.entry(item_id).or_default().push(kind);
    }

    for row in manifest.items {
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
        if report.imported_items % PROGRESS_EVERY == 0 && !progress(report.imported_items) {
            return Ok(report);
        }
    }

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

    let belongs = |row: &ExportedMember| {
        fillable.contains(&row.space_id) && item_ids.contains(&row.item_id)
    };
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

    progress(report.imported_items);
    Ok(report)
}

#[cfg(test)]
mod tests;
