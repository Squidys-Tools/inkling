//! Storing what a job made of an item, as `packages/library/src/storage/enrichment.ts` does.
//! None of it moves `updated_at`: the library sorts by that, and a card the user did not touch
//! should stay where it is.

use crate::cards::{detail, failed, utf16_prefix, x_post};
use crate::database::Library;
use crate::jobs::{enqueue, jobs_changed};
use crate::pictures;
use crate::queue::Job;
use crate::text::{http_url, non_empty};
use crate::writes::{begin, invalid, is_safe_item_id, new_id, not_found, now};
use rusqlite::params;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn save_metadata(library: &Library, id: &str, metadata: &Value) -> Result<(), String> {
    library
        .connection
        .execute(
            "UPDATE items SET metadata = ?2 WHERE id = ?1",
            [id, &metadata.to_string()],
        )
        .map_err(failed)?;
    Ok(())
}

/// Queues jobs and commits, then says so.
fn commit_with_jobs(
    library: &Library,
    transaction: rusqlite::Transaction,
    id: &str,
    kinds: &[&str],
) -> Result<(), String> {
    let mut told = false;
    for kind in kinds {
        told |= enqueue(library, id, kind)?.created && *kind == "generate_embedding";
    }
    transaction.commit().map_err(failed)?;
    if told {
        jobs_changed(library, id);
    }
    Ok(())
}

/// Text read from a picture or PDF, which its embedding then takes in.
pub fn store_text(library: &Library, id: &str, text: &str, engine: &str) -> Result<(), String> {
    let transaction = begin(library)?;
    let item = detail(library, id)?.ok_or_else(|| not_found(id))?;
    let mut metadata = item["metadata"].clone();
    if let Some(fields) = metadata.as_object_mut() {
        fields.shift_remove("ocrText");
    }
    metadata["ocrEngine"] = json!(engine);
    metadata["ocrCompletedAt"] = json!(now());
    transaction
        .execute(
            "UPDATE items SET ocr_text = ?2, metadata = ?3 WHERE id = ?1",
            [id, text, &metadata.to_string()],
        )
        .map_err(failed)?;
    commit_with_jobs(library, transaction, id, &["generate_embedding"])
}

pub fn store_embedding(
    library: &Library,
    id: &str,
    kind: &str,
    embedding: &Value,
) -> Result<(), String> {
    let vector = pictures::bytes(&embedding["bytes"])?;
    let dimension = embedding["dimension"].as_u64().unwrap_or_default();
    if dimension < 1 || vector.len() as u64 != dimension * 4 {
        return Err(invalid(
            "embedding vector dimension does not match its bytes",
        ));
    }
    library
        .connection
        .execute(
            "INSERT INTO item_embeddings (item_id, kind, model, dimension, vector, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(item_id, kind) DO UPDATE SET model = excluded.model,
             dimension = excluded.dimension, vector = excluded.vector,
             created_at = excluded.created_at",
            params![
                id,
                kind,
                embedding["model"].as_str(),
                dimension as i64,
                vector,
                now()
            ],
        )
        .map_err(failed)?;
    library.memory.written.update(|written| written + 1);
    Ok(())
}

/// What was read from a saved page. A title the user could have typed is never replaced.
pub fn apply_page(library: &Library, job: &Job, page: &Value) -> Result<(), String> {
    let field = |name: &str| non_empty(page[name].as_str());
    let url = http_url(page["canonicalUrl"].as_str().unwrap_or_default())
        .ok_or_else(|| invalid("sourceUrl must use HTTP or HTTPS and include a host"))?;
    let transaction = begin(library)?;
    let held: i64 = transaction
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE id = ?1 AND status = 'processing' AND worker_id = ?2",
            [&job.id, &job.worker_id],
            |row| row.get(0),
        )
        .map_err(failed)?;
    let Some(mut item) = detail(library, &job.item_id)?.filter(|_| held > 0) else {
        return Ok(());
    };
    let mut metadata: Map<String, Value> = item["metadata"]
        .as_object_mut()
        .map(std::mem::take)
        .unwrap_or_default();
    let pending = metadata.shift_remove("pendingUrlCapture");
    let untouched = pending.is_some_and(|pending| {
        pending.is_object()
            && pending["preserveTitle"] != true
            && pending.get("initialTitle") == Some(&item["title"])
    });
    metadata.insert("sourceUrl".into(), json!(url.as_str()));
    if let Some(text) = field("text") {
        metadata.insert("text".into(), json!(text));
        metadata.insert("extractedText".into(), json!(text));
    }
    for name in ["html", "author", "publishedDate", "extractor"] {
        if let Some(value) = field(name) {
            metadata.insert(name.into(), json!(value));
        }
    }
    for name in ["imageUrls", "imageDimensions", "safeEmbeds"] {
        if page[name].as_array().is_some_and(|list| !list.is_empty()) {
            metadata.insert(name.into(), page[name].clone());
        }
    }
    for name in ["social", "book"] {
        if page[name].is_object() {
            metadata.insert(name.into(), page[name].clone());
        }
    }
    let is_book = page["book"].is_object();
    let metadata = Value::Object(metadata);
    let post = x_post(&metadata);
    let title = field("title").filter(|_| untouched);
    let description = field("description")
        .or_else(|| field("text").map(|text| utf16_prefix(text, 180)))
        .filter(|_| non_empty(item["description"].as_str()).is_none());
    // A book page becomes a Book item; the stored kind is what cards, counts and Spaces read.
    transaction
        .execute(
            "UPDATE items SET kind = ?2, title = ?3, description = ?4, source_url = ?5,
             source_label = ?6, metadata = ?7 WHERE id = ?1",
            params![
                job.item_id,
                if is_book {
                    Some("book")
                } else {
                    item["kind"].as_str()
                },
                title.or(item["title"].as_str()),
                match non_empty(item["description"].as_str()) {
                    Some(_) => item["description"].as_str(),
                    None => description,
                },
                url.as_str(),
                url.host_str(),
                metadata.to_string()
            ],
        )
        .map_err(failed)?;
    let mut jobs = vec!["generate_embedding"];
    if post
        .as_ref()
        .is_some_and(|post| !pictures::of_post(post).is_empty())
    {
        jobs.push("x_post_media");
    }
    let pictured = field("html").is_some()
        || metadata["imageUrls"]
            .as_array()
            .is_some_and(|list| !list.is_empty());
    if post.is_none() && !is_book && pictured {
        jobs.push("article_images");
    }
    if is_book && item["thumbnailPath"].is_null() {
        jobs.push("book_cover");
    }
    commit_with_jobs(library, transaction, &job.item_id, &jobs)
}

/// A file's name and what is in it.
type File = (String, Vec<u8>);

/// Files written beside the library, waiting to be moved into an item's folder. What is not
/// moved goes when this does.
struct Staged {
    folder: PathBuf,
    names: Vec<String>,
}

impl Staged {
    async fn write(library: &Library, files: Vec<File>) -> Result<Staged, String> {
        let folder = library
            .database_path
            .with_file_name(format!(".inkling-media-{}", new_id()?));
        let staged = Staged {
            folder: folder.clone(),
            names: files.iter().map(|(name, _)| name.clone()).collect(),
        };
        // Off this thread, which answers the windows.
        tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&folder)?;
            files
                .iter()
                .try_for_each(|(name, bytes)| std::fs::write(folder.join(name), bytes))
        })
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
        Ok(staged)
    }

    fn place(&self, item_folder: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(item_folder)?;
        self.names
            .iter()
            .try_for_each(|name| std::fs::rename(self.folder.join(name), item_folder.join(name)))
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Writes files under fixed names in the item's own folder, so a retry replaces its earlier
/// copies, and records them. `record` runs once the files can be moved in without a wait, so no
/// delete comes between the row it reads and the files; without an answer nothing is kept.
async fn store_files<T>(
    library: &Library,
    id: &str,
    files: Vec<File>,
    record: impl FnOnce(&Value) -> Option<T>,
    save: impl FnOnce(T) -> Result<(), String>,
) -> Result<bool, String> {
    if !is_safe_item_id(id) {
        return Err(invalid("item id escaped the managed assets directory"));
    }
    if files.is_empty() {
        return Ok(false);
    }
    let staged = Staged::write(library, files).await?;
    let Some(changed) = detail(library, id)?.as_ref().and_then(record) else {
        return Ok(false);
    };
    staged
        .place(&library.assets().join("items").join(id))
        .map_err(|error| error.to_string())?;
    save(changed)?;
    jobs_changed(library, id);
    Ok(true)
}

/// An item's card image, when it still lacks one. An existing one is never replaced. With
/// `sized`, the picture's oriented size is kept too, which not every format says in its header.
pub async fn store_thumbnail(
    library: &Library,
    id: &str,
    kind: &str,
    thumbnail: &Value,
    sized: bool,
) -> Result<bool, String> {
    let files = vec![(
        "thumbnail.webp".to_string(),
        pictures::bytes(&thumbnail["bytes"])?,
    )];
    let lacks_one = |item: &Value| {
        (item["kind"] == kind && item["thumbnailPath"].is_null()).then(|| item["metadata"].clone())
    };
    store_files(library, id, files, lacks_one, |mut metadata| {
        if sized {
            metadata["mediaWidth"] = thumbnail["width"].clone();
            metadata["mediaHeight"] = thumbnail["height"].clone();
        }
        library
            .connection
            .execute(
                "UPDATE items SET thumbnail_path = ?2, metadata = ?3 WHERE id = ?1",
                [
                    id,
                    &format!("assets/items/{id}/thumbnail.webp"),
                    &metadata.to_string(),
                ],
            )
            .map_err(failed)?;
        Ok(())
    })
    .await
}

/// A downloaded picture: what the page or post calls it, and its bytes.
pub struct Picture {
    /// Its place in a post. A page's pictures have none, and go by their URL.
    pub slot: Option<String>,
    pub url: String,
    pub bytes: Vec<u8>,
}

/// A picture about to be stored: where it goes, without its bytes.
struct Named {
    slot: Option<String>,
    url: String,
    name: String,
    size: u64,
}

/// Each picture's file name, from its place or a hash of its URL, never from the URL itself.
fn named(pictures: Vec<Picture>) -> (Vec<Named>, Vec<File>) {
    let named = pictures.into_iter().filter_map(|picture| {
        let extension = pictures::extension(&picture.bytes)?;
        let name = match &picture.slot {
            Some(slot) => format!("x-{slot}.{extension}"),
            None => {
                let hash = Sha256::digest(&picture.url);
                let hash: String = hash[..16].iter().map(|b| format!("{b:02x}")).collect();
                format!("img-{hash}.{extension}")
            }
        };
        let stored = Named {
            slot: picture.slot,
            url: picture.url,
            name: name.clone(),
            size: picture.bytes.len() as u64,
        };
        Some((stored, (name, picture.bytes)))
    });
    named.unzip()
}

/// A post's pictures. One whose place now shows another URL keeps waiting for its own.
pub async fn store_post_pictures(
    library: &Library,
    id: &str,
    downloaded: Vec<Picture>,
) -> Result<bool, String> {
    let (stored, files) = named(downloaded);
    let with_paths = |item: &Value| {
        let mut metadata = item["metadata"].clone();
        let mut post = x_post(&metadata)?;
        for Named {
            slot, url, name, ..
        } in &stored
        {
            let slot = slot.as_deref().unwrap_or_default();
            pictures::keep_in_post(&mut post, slot, url, &format!("assets/items/{id}/{name}"));
        }
        metadata["social"] = post;
        Some(metadata)
    };
    store_files(library, id, files, with_paths, |metadata| {
        save_metadata(library, id, &metadata)
    })
    .await
}

pub async fn store_page_pictures(
    library: &Library,
    id: &str,
    downloaded: Vec<Picture>,
) -> Result<bool, String> {
    let (stored, files) = named(downloaded);
    let with_paths = |item: &Value| {
        let mut metadata = item["metadata"].clone();
        let mut local = pictures::local(&metadata);
        let mut bytes = metadata["localImageBytes"].as_u64().unwrap_or_default();
        for Named {
            url, name, size, ..
        } in &stored
        {
            let path = json!(format!("assets/items/{id}/{name}"));
            if local.insert(url.clone(), path).is_none() {
                bytes += size;
            }
        }
        let lead = pictures::lead(&metadata).and_then(|lead| local.get(&lead).cloned());
        metadata["localImages"] = Value::Object(local);
        metadata["localImageBytes"] = json!(bytes);
        if let Some(lead) = lead {
            metadata["leadImagePath"] = lead;
        }
        Some(metadata)
    };
    store_files(library, id, files, with_paths, |metadata| {
        save_metadata(library, id, &metadata)
    })
    .await
}

/// What an EPUB says of itself. Its title replaces only the file name it was saved under, never
/// one the user typed; its author and summary fill only what is empty.
pub fn apply_epub(library: &Library, id: &str, epub: &Value) -> Result<(), String> {
    let transaction = begin(library)?;
    let Some(item) = detail(library, id)?.filter(|item| item["kind"] == "book") else {
        return Ok(());
    };
    let mut metadata = item["metadata"].clone();
    let given = |value: &'_ Value| value.as_str().is_some_and(|text| !text.is_empty());
    let named_by_file = metadata.get("fileName") == Some(&item["title"]);
    let title = if given(&epub["title"]) && named_by_file {
        &epub["title"]
    } else {
        &item["title"]
    };
    if given(&epub["author"]) && non_empty(metadata["author"].as_str()).is_none() {
        metadata["author"] = epub["author"].clone();
    }
    let mut book = json!({ "coverUrls": [] });
    for (name, value) in metadata["book"].as_object().into_iter().flatten() {
        book[name] = value.clone();
    }
    if given(&epub["isbn"]) {
        book["isbn"] = epub["isbn"].clone();
    }
    if epub["pages"].as_f64().is_some_and(|pages| pages != 0.0) {
        book["pages"] = epub["pages"].clone();
    }
    metadata["book"] = book;
    let description = match non_empty(item["description"].as_str()) {
        Some(_) => item["description"].as_str(),
        None => non_empty(epub["description"].as_str()),
    };
    transaction
        .execute(
            "UPDATE items SET title = ?2, description = ?3, metadata = ?4 WHERE id = ?1",
            params![id, title.as_str(), description, metadata.to_string()],
        )
        .map_err(failed)?;
    transaction.commit().map_err(failed)?;
    jobs_changed(library, id);
    Ok(())
}

/// A color family and the share of the picture it covers.
fn covered(color: &Value) -> Option<(&str, f64)> {
    let family = color["family"].as_str()?;
    let coverage = color["coverage"].as_f64()?;
    (crate::colors::is_family(family) && coverage > 0.0 && coverage <= 1.0)
        .then_some((family, coverage))
}

pub fn store_palette(library: &Library, id: &str, found: &Value) -> Result<(), String> {
    let hex = |color: &Value| {
        color
            .as_str()
            .and_then(|color| color.strip_prefix('#'))
            .is_some_and(|digits| {
                digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit())
            })
    };
    if !found["palette"]
        .as_array()
        .is_some_and(|palette| palette.len() == 5 && palette.iter().all(hex))
    {
        return Err(invalid("image palette must contain five hex colors"));
    }
    let colors: Vec<(&str, f64)> = found["colors"]
        .as_array()
        .and_then(|colors| colors.iter().map(covered).collect())
        .filter(|colors: &Vec<_>| !colors.is_empty())
        .ok_or_else(|| invalid("image colors must name known families with coverage in (0, 1]"))?;
    let transaction = begin(library)?;
    let pictured = |item: &Value| item["kind"] == "image" || item["kind"] == "book";
    let Some(item) = detail(library, id)?.filter(pictured) else {
        return Ok(());
    };
    let mut metadata = item["metadata"].clone();
    metadata["palette"] = found["palette"].clone();
    save_metadata(library, id, &metadata)?;
    transaction
        .execute("DELETE FROM item_colors WHERE item_id = ?1", [id])
        .map_err(failed)?;
    for (family, coverage) in colors {
        transaction
            .execute(
                "INSERT INTO item_colors (item_id, family, coverage) VALUES (?1, ?2, ?3)",
                params![id, family, coverage],
            )
            .map_err(failed)?;
    }
    transaction.commit().map_err(failed)?;
    jobs_changed(library, id);
    Ok(())
}
