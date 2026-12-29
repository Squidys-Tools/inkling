//! Copying an item's files from one assets folder to another.

use super::manifest::{ExportedItem, ensure_no_symlink_components_under};
use super::zip_guard::validate_archive_entry_path;
use crate::SyncError;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The part of a recorded asset path below `assets/`. Nothing else in a library is an asset.
fn below_assets(recorded: &str) -> Result<String, SyncError> {
    validate_archive_entry_path(recorded)?
        .strip_prefix("assets/")
        .map(ToOwned::to_owned)
        .ok_or_else(|| SyncError::UnsafePath(recorded.to_owned()))
}

#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Copied {
    pub(super) files: u64,
    pub(super) bytes: u64,
    pub(super) skipped: u64,
}

impl Copied {
    pub(super) fn add(&mut self, other: Self) {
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
        if let Some(source) = source.filter(|path| path.is_file()) {
            copied.add(copy_missing_file(&source, &target)?);
        } else {
            tracing::warn!(asset = %rel, "a recorded asset file is missing");
            copied.skipped += 1;
        }
    }
    Ok(copied)
}

pub(super) fn recorded_assets(row: &ExportedItem) -> Result<Vec<String>, SyncError> {
    let mut recorded: Vec<String> = [&row.local_asset_path, &row.thumbnail_path]
        .into_iter()
        .flatten()
        .filter(|path| !path.trim().is_empty())
        .map(|path| below_assets(path))
        .collect::<Result<_, _>>()?;
    recorded.dedup();
    Ok(recorded)
}

pub(super) async fn copy_assets_off_thread(
    from: PathBuf,
    to: PathBuf,
    id: String,
    recorded: Vec<String>,
) -> Result<Copied, SyncError> {
    tokio::task::spawn_blocking(move || copy_item_assets(&from, &to, &id, &recorded))
        .await
        .map_err(io::Error::other)?
}
