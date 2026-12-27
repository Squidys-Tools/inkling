//! Saving files and screenshots, as `packages/library/src/storage/files.ts` and
//! `screenshot-title.ts` do.

use crate::cards::{self, failed};
use crate::database::Library;
use crate::fingerprint::{self, coarsely_alike, finely_alike, Fingerprint};
use crate::jobs::{enqueue, jobs_changed};
use crate::rpc::Failure;
use crate::text::{non_empty, trim};
use crate::writes::{adopt, begin, invalid, items_changed, new_id, not_found, now, text};
use base64::prelude::{Engine, BASE64_STANDARD};
use fancy_regex::Regex;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const MAX_FILE_BYTES: usize = 50 * 1024 * 1024;

/// `UNSUPPORTED_IMAGE_ERROR` in `packages/contracts/src/library.ts`.
pub const NOT_AN_IMAGE: Failure = Failure {
    message: std::borrow::Cow::Borrowed("Input buffer contains unsupported image format"),
    code: Some("unsupported-image"),
};

/// The name as every system can store it.
fn file_name(given: &str) -> Result<String, String> {
    let name: String = trim(given)
        .chars()
        .map(|c| {
            if r#"\/:*?"<>|"#.contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name.trim_end_matches(['.', ' ']);
    if name.is_empty() {
        return Err(invalid("fileName must contain a usable file name"));
    }
    let mut name: String = name.chars().take(128).collect();
    // Linux and macOS allow a name 255 bytes, and a character can take four.
    while name.len() > 250 {
        name.pop();
    }
    if name.starts_with('.') {
        name.insert(0, '_');
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let is_device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|port| {
            stem.strip_prefix(port)
                .is_some_and(|number| matches!(number.as_bytes(), [b'1'..=b'9']))
        });
    if is_device {
        name.insert(0, '_');
    }
    Ok(name)
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_lowercase()
}

fn kind(asked: Option<&str>, mime: Option<&str>, name: &str) -> Result<&'static str, String> {
    if let Some(asked) = non_empty(asked) {
        return match asked.to_lowercase().as_str() {
            "image" => Ok("image"),
            "pdf" => Ok("pdf"),
            "video" => Ok("video"),
            "book" => Ok("book"),
            "file" | "other" => Ok("file"),
            _ => Err(invalid("kind must be image, pdf, video, book, or file")),
        };
    }
    let mime = mime.unwrap_or_default();
    let extension = extension(name);
    Ok(match extension.as_str() {
        _ if mime.starts_with("image/") => "image",
        "avif" | "bmp" | "gif" | "ico" | "jpeg" | "jpg" | "png" | "tif" | "tiff" | "webp" => {
            "image"
        }
        _ if mime == "application/pdf" => "pdf",
        "pdf" => "pdf",
        _ if mime == "application/epub+zip" => "book",
        "epub" => "book",
        _ if mime.starts_with("video/") => "video",
        "avi" | "m4v" | "mkv" | "mov" | "mp4" | "mpeg" | "webm" | "wmv" => "video",
        _ => "file",
    })
}

/// Writes a small file of the service's own whole or not at all, for its user's eyes only.
pub fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let temporary = path.with_extension(format!("{}.tmp", new_id().map_err(io::Error::other)?));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let saved = options
        .open(&temporary)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| std::fs::rename(&temporary, path));
    if saved.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    saved
}

/// A folder that goes again unless what it was made for was saved, whatever stopped that.
pub struct Folder {
    pub path: PathBuf,
    pub is_kept: bool,
}

impl Folder {
    pub fn new(path: PathBuf) -> Self {
        Folder {
            path,
            is_kept: false,
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if !self.is_kept {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

/// A file written to its folder, with all that saving its item needs.
struct Written {
    id: String,
    folder: Folder,
    name: String,
    mime: Option<String>,
    kind: &'static str,
    hash: String,
    fingerprint: Option<Fingerprint>,
    metadata: Value,
    is_sample: bool,
}

fn hash_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn write(input: &Value, bytes: &[u8], items: &Path) -> Result<Written, Failure> {
    let name = file_name(text(input, "fileName").unwrap_or_default())?;
    let mime = non_empty(text(input, "mimeType")).map(str::to_lowercase);
    let kind = kind(text(input, "kind"), mime.as_deref(), &name)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(invalid("file exceeds the 50 MB input limit").into());
    }
    if bytes.is_empty() {
        return Err(invalid("file bytes cannot be empty").into());
    }
    let mut metadata = json!({ "fileName": name, "mimeType": mime, "byteLength": bytes.len() });
    let mut fingerprint = None;
    if kind == "image" {
        // The fingerprint is the one decode a save waits for; the rest is the jobs' work.
        if let Some((width, height)) = fingerprint::size(bytes).map_err(|_| NOT_AN_IMAGE)? {
            metadata["mediaWidth"] = json!(width);
            metadata["mediaHeight"] = json!(height);
        }
        // A damaged picture must not cost the user the save.
        fingerprint = std::panic::catch_unwind(|| fingerprint::fingerprint(bytes)).unwrap_or(None);
    }
    let is_sample = input["sample"] == true;
    if is_sample {
        metadata["sample"] = json!(true);
    }
    let id = new_id()?;
    let folder = Folder::new(items.join(&id));
    std::fs::create_dir_all(&folder.path)
        .and_then(|()| std::fs::write(folder.path.join(&name), bytes))
        .map_err(|error| error.to_string())?;
    Ok(Written {
        hash: hash_of(bytes),
        id,
        folder,
        name,
        mime,
        kind,
        fingerprint,
        metadata,
        is_sample,
    })
}

/// The image the library already has that this one repeats, archived or not.
fn near_identical(library: &Library, image: &Fingerprint) -> rusqlite::Result<Option<String>> {
    let mut alike = library.connection.prepare_cached(
        "SELECT f.item_id, f.coarse FROM item_image_fingerprints f
         JOIN items i ON i.id = f.item_id ORDER BY i.archived, i.created_at",
    )?;
    let mut rows = alike.query([])?;
    while let Some(row) = rows.next()? {
        if !coarsely_alike(&image.coarse, row.get_ref(1)?.as_blob()?) {
            continue;
        }
        let id: String = row.get(0)?;
        let fine: Vec<u8> = library.connection.query_row(
            "SELECT fingerprint FROM item_image_fingerprints WHERE item_id = ?1",
            [&id],
            |row| row.get(0),
        )?;
        if finely_alike(&image.fine, &fine) {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

enum Saved {
    Created,
    Restored,
    Existing,
}

fn jobs_of(kind: &str) -> &'static [&'static str] {
    match kind {
        // A photo can be found by what it shows before its text is read, which can take long.
        "image" => &["image_thumbnail", "generate_embedding", "ocr_image"],
        "pdf" => &["ocr_pdf_page", "generate_embedding"],
        // Ahead of the embedding, so the card has its picture before a model loads.
        "video" => &["video_poster", "generate_embedding"],
        "book" => &["book_cover", "generate_embedding"],
        _ => &["generate_embedding"],
    }
}

/// Looks for the same file and adds it if there is none, inside the caller's transaction, so
/// that two saves of one file at once make one item.
fn insert(library: &Library, file: &Written) -> Result<(String, Saved), String> {
    let at = now();
    let database = &library.connection;
    let same: Option<String> = database
        .query_row(
            "SELECT id FROM items WHERE content_hash = ?1 ORDER BY archived, created_at LIMIT 1",
            [&file.hash],
            |row| row.get(0),
        )
        .optional()
        .map_err(failed)?;
    let found = match (same, &file.fingerprint) {
        (None, Some(image)) => near_identical(library, image).map_err(failed)?,
        (same, _) => same,
    };
    if let Some(id) = found {
        if !file.is_sample {
            adopt(library, &id)?;
        }
        let restored = database
            .execute(
                "UPDATE items SET archived = 0, updated_at = ?1 WHERE id = ?2 AND archived = 1",
                params![at, id],
            )
            .map_err(failed)?;
        let saved = if restored > 0 {
            Saved::Restored
        } else {
            Saved::Existing
        };
        return Ok((id, saved));
    }
    let Written { id, name, .. } = file;
    database
        .execute(
            "INSERT INTO items (id, kind, title, body, body_format, source_label,
             local_asset_path, metadata, ocr_text, content_hash, created_at, updated_at)
             VALUES (?1, ?2, ?3, '', 'md', ?4, ?5, ?6, '', ?7, ?8, ?8)",
            params![
                id,
                file.kind,
                name,
                file.mime,
                format!("assets/items/{id}/{name}"),
                file.metadata.to_string(),
                file.hash,
                at
            ],
        )
        .map_err(failed)?;
    if let Some(image) = &file.fingerprint {
        database
            .execute(
                "INSERT INTO item_image_fingerprints (item_id, coarse, fingerprint)
                 VALUES (?1, ?2, ?3)",
                params![id, image.coarse, image.fine],
            )
            .map_err(failed)?;
    }
    for job in jobs_of(file.kind) {
        enqueue(library, id, job)?;
    }
    Ok((id.clone(), Saved::Created))
}

/// After the save has committed: keeps the file, and tells the windows.
fn announce(library: &Library, file: &mut Written, id: &str, saved: &Saved) {
    match saved {
        Saved::Created => {
            file.folder.is_kept = true;
            for job in jobs_of(file.kind) {
                // A card's own picture is drawn without a word.
                if !matches!(*job, "image_thumbnail" | "video_poster" | "book_cover") {
                    jobs_changed(library, id);
                }
            }
            items_changed(library, &[id]);
        }
        Saved::Restored => {
            items_changed(library, &[id]);
            crate::writes::spaces_changed(library);
        }
        Saved::Existing => {}
    }
}

/// Takes the bytes out of the call and does the slow part off this thread, which answers others.
async fn off_thread<T: Send + 'static>(
    library: &Library,
    input: &mut Value,
    work: impl FnOnce(&Value, Vec<u8>, &Path) -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    let mut input = input.take();
    let items = library.assets().join("items");
    tokio::task::spawn_blocking(move || {
        let bytes = match input["bytes"].take() {
            Value::String(encoded) => BASE64_STANDARD.decode(encoded).ok(),
            _ => None,
        };
        let bytes = bytes.ok_or_else(|| invalid("file bytes could not be read"))?;
        work(&input, bytes, &items)
    })
    .await
    .map_err(|error| error.to_string())?
}

pub async fn save(library: &Library, input: &mut Value) -> Result<Value, Failure> {
    let mut file = off_thread(library, input, |input, bytes, items| {
        write(input, &bytes, items)
    })
    .await?;
    let transaction = begin(library)?;
    let (id, saved) = insert(library, &file)?;
    let mut item = cards::detail(library, &id)?.ok_or_else(|| not_found(&id))?;
    transaction.commit().map_err(failed)?;
    announce(library, &mut file, &id, &saved);
    item["existing"] = json!(!matches!(saved, Saved::Created));
    if matches!(saved, Saved::Restored) {
        item["restored"] = json!(true);
    }
    Ok(item)
}

const SCREENSHOT_HASH: &str =
    "(CASE WHEN json_valid(metadata) THEN json_extract(metadata, '$.screenshotHash') END)";

fn imported(library: &Library, hash: &str) -> Result<bool, String> {
    library
        .connection
        .query_row(
            &format!(
                "SELECT EXISTS (SELECT 1 FROM items WHERE id = 'screenshot-' || ?1
                 OR {SCREENSHOT_HASH} = ?1)"
            ),
            [hash],
            |row| row.get(0),
        )
        .map_err(failed)
}

/// Whether the screenshot is new. One imported before stays as it is, in the Trash too.
pub async fn save_screenshot(library: &Library, input: &mut Value) -> Result<Value, Failure> {
    let read = off_thread(library, input, |input, bytes, _| Ok((input.clone(), bytes)));
    let (input, bytes) = read.await?;
    Ok(json!(save_picture(library, input, bytes).await?))
}

/// As `save_screenshot`, for a file this service read itself.
pub async fn save_picture(
    library: &Library,
    mut input: Value,
    bytes: Vec<u8>,
) -> Result<bool, Failure> {
    if bytes.is_empty() || bytes.len() > MAX_FILE_BYTES {
        return Err(invalid("screenshot exceeds the image input limit").into());
    }
    let hashed = tokio::task::spawn_blocking(move || (hash_of(&bytes), bytes));
    let (hash, bytes) = hashed.await.map_err(|error| error.to_string())?;
    // Each scan of the screenshots folder ends here for most, before any work on the picture.
    if imported(library, &hash)? {
        return Ok(false);
    }
    let items = library.assets().join("items");
    input["kind"] = json!("image");
    let mut file = tokio::task::spawn_blocking(move || write(&input, &bytes, &items))
        .await
        .map_err(|error| error.to_string())??;
    let transaction = begin(library)?;
    if imported(library, &hash)? {
        return Ok(false);
    }
    let (id, saved) = insert(library, &file)?;
    if matches!(saved, Saved::Created) {
        let title = screenshot_title(&library.connection, &file.name, &id)?;
        library
            .connection
            .execute(
                "UPDATE items SET metadata = json_set(metadata, '$.screenshotHash', ?1),
                 title = ?2, source_label = 'Screenshots' WHERE id = ?3",
                params![hash, title, id],
            )
            .map_err(failed)?;
    }
    transaction.commit().map_err(failed)?;
    announce(library, &mut file, &id, &saved);
    Ok(matches!(saved, Saved::Created))
}

/// A date, a short gap, then a time with optional seconds, as the systems name screenshots.
/// `screenshot-title.ts` lists them.
static STAMPED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?ix)(?<![0-9])(20[0-9]{2})[-_.]?([0-9]{2})[-_.]?([0-9]{2})
          (?:[^0-9]{1,10}?([0-9]{1,2})[.:_-]?([0-9]{2})(?:[.:_-]?([0-9]{2}))?(?![0-9])
          (?:\s*([ap])\.?m\b)?)?",
    )
    .expect("a valid pattern")
});

/// The day and the time in a file's own name.
fn stamp(name: &str) -> Option<(String, Option<String>)> {
    let found = STAMPED.captures(name).ok()??;
    let part = |group: usize| found.get(group).map(|part| part.as_str());
    let number = |group: usize| part(group).and_then(|digits| digits.parse::<u32>().ok());
    let (month, day) = (number(2)?, number(3)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let date = format!("{}-{}-{}", part(1)?, part(2)?, part(3)?);
    let time = || {
        let mut hour = number(4)?;
        if let Some(half) = part(7) {
            if !(1..=12).contains(&hour) {
                return None;
            }
            hour = hour % 12
                + if half.eq_ignore_ascii_case("p") {
                    12
                } else {
                    0
                };
        }
        if hour > 23 || number(5)? > 59 || number(6).unwrap_or(0) > 59 {
            return None;
        }
        let seconds = part(6).map_or(String::new(), |seconds| format!(".{seconds}"));
        Some(format!("{hour:02}.{}{seconds}", part(5)?))
    };
    Some((date, time()))
}

/// "Screenshot - 2026-11-15 11.48.27.png": the moment in the file's own name, or else the local
/// time it was saved.
pub fn screenshot_title(connection: &Connection, name: &str, id: &str) -> Result<String, String> {
    let when = match stamp(name) {
        Some((date, Some(time))) => format!("{date} {time}"),
        Some((date, None)) => date,
        None => connection
            .query_row(
                "SELECT strftime('%Y-%m-%d %H.%M.%S', created_at / 1000, 'unixepoch', 'localtime')
                 FROM items WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .map_err(failed)?,
    };
    let extension = extension(name);
    let dot = if extension.is_empty() { "" } else { "." };
    Ok(format!("Screenshot - {when}{dot}{extension}"))
}
