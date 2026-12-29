//! The one way a file becomes an item, whatever brought it: a drop, a paste, a
//! screenshot, an agent, or a saved link that turned out to be a picture or a PDF.

use inkling_core::{LibraryPaths, PathError, new_id};
use inkling_db::repo::items::{CONTENT_HASH, NewFileItem};
use inkling_db::{DbError, LibraryDb};
use inkling_media::near;
use inkling_protocol::{CapturedItem, ItemKind};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Largest file accepted into the library.
pub const MAX_FILE_BYTES: usize = 50 * 1024 * 1024;
const MAX_NAME_BYTES: usize = 120;
/// Every item's thumbnail has this name, so no saved file may.
pub const THUMBNAIL_NAME: &str = "thumb.png";

#[derive(Debug, Error)]
pub enum FileError {
    #[error("the file is empty")]
    Empty,
    #[error("the file is larger than the {} MB limit", MAX_FILE_BYTES / (1024 * 1024))]
    TooLarge,
    #[error("database error: {0}")]
    Db(#[from] DbError),
    #[error("asset path error: {0}")]
    Path(#[from] PathError),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Default)]
pub struct NewFile<'a> {
    pub name: &'a str,
    pub mime_type: Option<&'a str>,
    /// What the caller says it is, when it says.
    pub kind: Option<&'a str>,
    pub bytes: &'a [u8],
    pub source_label: Option<&'a str>,
    pub sample: bool,
}

/// What a file is, by what the caller asked for, its type, then its name.
#[must_use]
pub fn file_kind(requested: Option<&str>, mime_type: Option<&str>, name: &str) -> ItemKind {
    if let Some(
        kind
        @ (ItemKind::Image | ItemKind::Pdf | ItemKind::Video | ItemKind::Book | ItemKind::File),
    ) = requested.and_then(ItemKind::parse)
    {
        return kind;
    }
    let extension = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mime = mime_type.unwrap_or_default().to_ascii_lowercase();
    if mime.starts_with("image/")
        || matches!(
            extension.as_str(),
            "avif" | "bmp" | "gif" | "ico" | "jpeg" | "jpg" | "png" | "tif" | "tiff" | "webp"
        )
    {
        ItemKind::Image
    } else if mime == "application/pdf" || extension == "pdf" {
        ItemKind::Pdf
    } else if mime == "application/epub+zip" || extension == "epub" {
        ItemKind::Book
    } else if mime.starts_with("video/")
        || matches!(
            extension.as_str(),
            "avi" | "m4v" | "mkv" | "mov" | "mp4" | "mpeg" | "webm" | "wmv"
        )
    {
        ItemKind::Video
    } else {
        ItemKind::File
    }
}

/// The name a file is stored under: safe in a path and a URL, its extension kept.
#[must_use]
pub fn asset_name(raw: &str) -> String {
    let safe = |part: &str, most: usize| -> String {
        part.chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            .take(most)
            .collect()
    };
    let (stem, extension) = raw.rsplit_once('.').unwrap_or((raw, ""));
    let extension = safe(extension, 16);
    let stem = safe(stem, MAX_NAME_BYTES - extension.len() - 1);
    let stem = stem.trim_matches('.');
    let stem = if stem.is_empty() { "file" } else { stem };
    let name = if extension.is_empty() {
        stem.to_owned()
    } else {
        format!("{stem}.{extension}")
    };
    if name.eq_ignore_ascii_case(THUMBNAIL_NAME) {
        format!("original-{name}")
    } else {
        name
    }
}

/// The path, relative to the library, of an item's asset.
#[must_use]
pub fn asset_rel_path(item_id: &str, name: &str) -> String {
    format!("assets/items/{item_id}/{name}")
}

/// Writes `bytes` as an item's own file and returns its path relative to the library.
pub async fn write_asset(
    paths: &LibraryPaths,
    item_id: &str,
    name: &str,
    bytes: &[u8],
) -> Result<String, FileError> {
    let target = paths.plan_item_asset(item_id, name)?;
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(&target, bytes).await?;
    Ok(asset_rel_path(item_id, name))
}

/// What a card needs to know about a file before any job has read it.
#[must_use]
pub fn file_metadata(
    kind: ItemKind,
    name: &str,
    mime_type: Option<&str>,
    bytes: &[u8],
) -> Map<String, Value> {
    let mut meta = Map::new();
    meta.insert("fileName".to_owned(), name.into());
    if let Some(mime) = mime_type {
        meta.insert("mimeType".to_owned(), mime.into());
    }
    meta.insert("fileSizeBytes".to_owned(), bytes.len().into());
    // A header read, so the card takes the picture's shape at once.
    if kind == ItemKind::Image
        && let Ok((width, height)) = inkling_media::oriented_dimensions(bytes)
    {
        meta.insert("mediaWidth".to_owned(), width.into());
        meta.insert("mediaHeight".to_owned(), height.into());
    }
    meta
}

/// Saves a file as an item of its kind and queues the jobs that read it.
pub async fn save_file(
    db: &LibraryDb,
    paths: &LibraryPaths,
    file: NewFile<'_>,
) -> Result<CapturedItem, FileError> {
    if file.bytes.is_empty() {
        return Err(FileError::Empty);
    }
    if file.bytes.len() > MAX_FILE_BYTES {
        return Err(FileError::TooLarge);
    }
    // The title is the name the file had; only the path on disk is made safe.
    let title = file
        .name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .trim();
    let name = asset_name(title);
    let kind = file_kind(file.kind, file.mime_type, &name);
    let mut metadata = file_metadata(kind, title, file.mime_type, file.bytes);
    if file.sample {
        metadata.insert("sample".to_owned(), true.into());
    }
    let sha256 = hex(&Sha256::digest(file.bytes));
    metadata.insert(CONTENT_HASH.to_owned(), sha256.clone().into());
    // A full decode, so it stays off the async threads.
    let picture = if kind == ItemKind::Image {
        let bytes = file.bytes.to_vec();
        tokio::task::spawn_blocking(move || near::fingerprint(&bytes))
            .await
            .unwrap_or_default()
    } else {
        None
    };
    // Held until the item is in, so that two saves of one file make one item.
    let _intake = db.intake().await;
    if !file.sample {
        if let Some(existing) = db.find_same_file(&sha256).await? {
            return Ok(existing);
        }
        if let Some(ref new) = picture
            && let Some(existing) = db
                .find_same_picture(
                    |held| near::coarsely_alike(held, &new.coarse),
                    |held| near::grids_alike(held, &new.grid),
                )
                .await?
        {
            return Ok(existing);
        }
    }
    let id = new_id();
    let local_asset_path = write_asset(paths, &id, &name, file.bytes).await?;
    let created = db
        .create_file_item(NewFileItem {
            id: id.clone(),
            kind,
            title: title.chars().take(250).collect(),
            source_label: file.source_label.map(ToOwned::to_owned),
            local_asset_path,
            metadata,
        })
        .await;
    if created.is_err() {
        let _ = tokio::fs::remove_dir_all(paths.item_assets_dir(&id)?).await;
    }
    let created = created?;
    if let Some(picture) = picture
        && let Err(error) = db.save_fingerprint(&id, picture.coarse, picture.grid).await
    {
        // The picture is saved; only matching near copies of it is lost.
        tracing::warn!(%error, "could not keep the picture's fingerprint");
    }
    Ok(created)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// The single saved file of an item that records no path to it.
fn only_asset(directory: &Path) -> Option<PathBuf> {
    let mut files = std::fs::read_dir(directory)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter(|entry| entry.file_name() != THUMBNAIL_NAME)
        .map(|entry| entry.path());
    let first = files.next()?;
    files.next().is_none().then_some(first)
}

/// Turns the empty notes that added files were once saved as back into the files
/// they are. Their titles are kept. Returns the ids of the items repaired.
pub async fn repair_file_notes(
    db: &LibraryDb,
    paths: &LibraryPaths,
) -> Result<Vec<String>, FileError> {
    let mut repaired = Vec::new();
    for note in db.blank_notes().await? {
        let rel = if let Some(rel) = note.local_asset_path {
            rel
        } else {
            let found = only_asset(&paths.item_assets_dir(&note.id)?);
            let Some(name) = found.as_deref().and_then(|p| p.file_name()?.to_str()) else {
                continue;
            };
            asset_rel_path(&note.id, name)
        };
        let Ok(path) = paths.resolve_existing_asset(&rel) else {
            continue;
        };
        let Ok(bytes) = tokio::fs::read(&path).await else {
            continue;
        };
        let name = rel.rsplit('/').next().unwrap_or_default();
        let kind = file_kind(None, None, name);
        db.set_item_file(
            &note.id,
            kind,
            &rel,
            file_metadata(kind, name, None, &bytes),
        )
        .await?;
        repaired.push(note.id);
    }
    Ok(repaired)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_names_stay_in_their_folder_and_keep_their_extension() {
        assert_eq!(asset_name("report_2026-01.pdf"), "report_2026-01.pdf");
        assert_eq!(asset_name("日本.png"), "file.png");
        assert_eq!(asset_name("../../etc/passwd"), "file.etcpasswd");
        for empty in ["///", ".", "..", ""] {
            assert_eq!(asset_name(empty), "file", "{empty:?}");
        }
        assert_eq!(asset_name("Thumb.PNG"), "original-Thumb.PNG");
        let long = format!("{}.pdf", "a".repeat(200));
        assert!(asset_name(&long).len() <= MAX_NAME_BYTES);
        assert_eq!(
            Path::new(&asset_name(&long)).extension(),
            Some("pdf".as_ref())
        );
    }
}
