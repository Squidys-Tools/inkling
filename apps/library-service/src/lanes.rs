//! What runs the queued jobs, and what each job does, as `packages/library/src/jobs` has it. The
//! computing is the worker's; the reading and writing of the library is here.

use crate::cards::{detail, failed};
use crate::database::Library;
use crate::download::{self, Purpose};
use crate::epub;
use crate::formats;
use crate::jobs::enqueue;
use crate::log;
use crate::ocr;
use crate::page;
use crate::pdf;
use crate::pictures;
use crate::queue::{self, Backfill, Job, LEASE_MILLIS};
use crate::results::{self, Picture};
use crate::search::IMAGE_MODEL;
use crate::text::{markdown_to_plain_text, non_empty, trim};
use crate::thumbnail;
use crate::worker::{Answer, Stopped};
use crate::writes::{begin, invalid, items_changed, new_id};
use base64::prelude::{Engine, BASE64_STANDARD};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;
use tokio::sync::Semaphore;

/// Main-lane jobs that run at once. Each item's own jobs still run one at a time, in order.
const MAIN_LANES: usize = 4;
/// Finds the retries whose wait has ended, which nothing announces.
const POLL: Duration = Duration::from_secs(5);
const MOST_PAGE_PICTURE_BYTES: u64 = 40 * 1024 * 1024;

const MAIN: &[&str] = &[
    "enrich_url",
    "ocr_image",
    "ocr_pdf_page",
    "pdf_thumbnail",
    "image_palette",
    "article_images",
    "generate_embedding",
];
/// Apart from the rest because a new card waits on these, and reading a picture's text or
/// loading a model can hold the main lanes for minutes.
const THUMBNAILS: &[&str] = &[
    "image_thumbnail",
    "video_poster",
    "x_post_media",
    "book_cover",
];
/// A saved page shows only its domain until this runs. It keeps the main lanes' order for each
/// item: a page's text landing mid-embedding would leave it out of the index.
const PAGES: &[&str] = &["enrich_url"];

/// Hands back what an earlier run left, then runs every lane for as long as the service does. A
/// service that stops leaves its jobs marked as running, and the next one starts with this.
pub fn start(library: &Rc<Library>) -> Result<(), String> {
    queue::recover(library)?;
    for lane in 0..MAIN_LANES {
        // Only one runs the backfill, so it never queues the same work twice at once.
        let backfill = (lane == 0).then(Backfill::new);
        tokio::task::spawn_local(run(library.clone(), new_id()?, MAIN, MAIN, backfill));
    }
    for (kinds, item_kinds) in [(THUMBNAILS, THUMBNAILS), (PAGES, MAIN)] {
        tokio::task::spawn_local(run(library.clone(), new_id()?, kinds, item_kinds, None));
    }
    Ok(())
}

async fn run(
    library: Rc<Library>,
    id: String,
    kinds: &'static [&'static str],
    item_kinds: &'static [&'static str],
    mut backfill: Option<Backfill>,
) {
    loop {
        // Most jobs need the worker, so none is claimed while there is none to start.
        library.worker.available().await;
        let queued = library.queued.notified();
        let mut next = || {
            if let Some(job) = queue::claim(&library, &id, kinds, item_kinds)? {
                return Ok(Some(job));
            }
            let Some(backfill) = &mut backfill else {
                return Ok(None);
            };
            let seen = Backfill::start(&library)?;
            backfill.next(&library)?;
            let job = queue::claim(&library, &id, kinds, item_kinds)?;
            if job.is_none() {
                Backfill::finish(&library, seen);
            }
            Ok::<_, String>(job)
        };
        let ran = match next() {
            Ok(Some(job)) => run_job(&library, &job).await.map(|()| true),
            Ok(None) => Ok(false),
            Err(error) => Err(error),
        };
        if let Err(error) = &ran {
            log::failed("a job lane failed", error);
        }
        if ran != Ok(true) {
            let _ = tokio::time::timeout(POLL, queued).await;
        }
    }
}

/// Ceilings only a hung decoder, model or fetch should reach. Four lanes can share two text
/// readers, so those get three or four times what a lone job would.
fn minutes(kind: &str) -> u64 {
    match kind {
        "ocr_image" => 40,
        "ocr_pdf_page" => 90,
        "generate_embedding" => 30,
        "article_images" => 3,
        // Read here first, and again by the worker when that takes too long.
        "enrich_url" => 4,
        _ => 2,
    }
}

async fn run_job(library: &Library, job: &Job) -> Result<(), String> {
    let limit = minutes(&job.kind);
    let work = tokio::time::timeout(Duration::from_secs(limit * 60), process(library, job));
    let renewed = async {
        loop {
            tokio::time::sleep(Duration::from_millis(LEASE_MILLIS as u64 / 2)).await;
            let _ = job.renew(library);
        }
    };
    let ended = tokio::select! {
        ended = work => ended,
        () = renewed => return Ok(()),
    };
    match ended {
        Ok(Ok(())) => {
            // Its result may be on the item's card.
            items_changed(library, &[&job.item_id]);
            job.complete(library)
        }
        Ok(Err(Stopped::Postponed)) => job.release(library),
        Ok(Err(Stopped::Failed { reason, permanent })) => job.fail(library, &reason, permanent),
        Err(_) => job.fail(
            library,
            &format!("{} timed out after {limit}m", job.kind),
            false,
        ),
    }?;
    Ok(())
}

async fn process(library: &Library, job: &Job) -> Result<(), Stopped> {
    let item = item(library, job)?;
    match job.kind.as_str() {
        "enrich_url" => enrich_url(library, job, &item).await,
        "ocr_image" => ocr_image(library, job, &item).await,
        "ocr_pdf_page" => ocr_pdf(library, job, &item).await,
        "generate_embedding" => embed(library, job, &item).await,
        "image_thumbnail" => {
            of_kind(&item, "image")?;
            draw(library, &item, "imageThumbnail").await
        }
        "pdf_thumbnail" => draw(library, &item, "pdfThumbnail").await,
        "video_poster" => {
            of_kind(&item, "video")?;
            draw(library, &item, "videoPoster").await
        }
        "image_palette" => palette(library, &item).await,
        "x_post_media" => post_pictures(library, &item).await,
        "article_images" => {
            of_kind(&item, "url")?;
            page_pictures(library, &item).await
        }
        "book_cover" => {
            of_kind(&item, "book")?;
            book_cover(library, job, item).await
        }
        other => Err(format!("{other} is not a job this service runs").into()),
    }
}

fn item(library: &Library, job: &Job) -> Result<Value, String> {
    detail(library, &job.item_id)?.ok_or_else(|| "item not found".into())
}

fn of_kind(item: &Value, kind: &str) -> Result<(), String> {
    if item["kind"] == kind {
        Ok(())
    } else {
        Err(format!("{kind} item not found"))
    }
}

fn id(item: &Value) -> &str {
    item["id"].as_str().unwrap_or_default()
}

/// The payload for a call about one of the item's files. The worker reads it by its absolute
/// path, so it has to be inside the library's own folder, links followed.
pub fn file(library: &Library, path: &Value) -> Result<Value, String> {
    let path = path
        .as_str()
        .filter(|path| !path.is_empty())
        .ok_or("item has no local asset path")?
        .replace('\\', "/");
    let inside = path
        .strip_prefix("assets/")
        .ok_or_else(|| invalid("asset path must be relative to the managed assets directory"))?;
    let unsafe_part = |part: &str| matches!(part, "" | "." | "..") || part.contains(':');
    if inside.split('/').any(unsafe_part) {
        return Err(invalid("asset path contains an unsafe segment"));
    }
    let real = |path: std::path::PathBuf| {
        std::fs::canonicalize(&path).map_err(|error| format!("{error}: {}", path.display()))
    };
    let found = real(library.assets().join(inside))?;
    if !found.starts_with(real(library.assets())?) {
        return Err(invalid("asset path escaped the managed assets directory"));
    }
    let found = found.to_string_lossy();
    // Windows spells a canonical path in a form Node's file calls take only in part.
    Ok(json!({ "path": found.strip_prefix(r"\\?\").unwrap_or(&found) }))
}

fn queue_one(library: &Library, id: &str, kind: &str) -> Result<(), String> {
    let transaction = begin(library)?;
    enqueue(library, id, kind)?;
    transaction.commit().map_err(failed)
}

async fn enrich_url(library: &Library, job: &Job, item: &Value) -> Result<(), Stopped> {
    let url = item["sourceUrl"]
        .as_str()
        .filter(|url| !url.is_empty())
        .ok_or_else(|| "URL item has no source URL".to_string())?;
    let page = match page::read(library, url).await? {
        Some(page) => page,
        None => {
            let request = json!({ "url": url });
            library.worker.ask("extractUrl", request).await?
        }
    };
    Ok(results::apply_page(library, job, &page)?)
}

async fn ocr_image(library: &Library, job: &Job, item: &Value) -> Result<(), Stopped> {
    job.progress(library, 0, 1, "Reading image")?;
    let image = file(library, &item["localAssetPath"])?;
    let text = ocr::recognize(library, image).await?;
    let text = text.as_str().unwrap_or_default();
    if text.is_empty() {
        job.progress(library, 1, 1, "No text found")?;
    } else {
        results::store_text(library, id(item), text, "tesseract.js")?;
        job.progress(library, 1, 1, "Image text indexed")?;
    }
    Ok(())
}

async fn ocr_pdf(library: &Library, job: &Job, item: &Value) -> Result<(), Stopped> {
    let mut request = file(library, &item["localAssetPath"])?;
    request["firstPageThumbnail"] = json!(item["thumbnailPath"].is_null());
    // Whatever comes of the text, a PDF still without a card image gets another try at one.
    let read = read_pdf(library, job, item, request).await;
    if detail(library, id(item))?.is_some_and(|item| item["thumbnailPath"].is_null()) {
        library.missing_pdf_page.set(true);
    }
    let read = read?;
    let pages = read["pageCount"].as_i64().unwrap_or_default();
    let text = read["text"].as_str().unwrap_or_default();
    if text.is_empty() {
        job.progress(library, pages, pages, "No text found")?;
    } else {
        let engine = read["engine"].as_str().unwrap_or_default();
        results::store_text(library, id(item), text, engine)?;
        job.progress(library, pages, pages, "PDF text indexed")?;
    }
    Ok(())
}

async fn read_pdf(
    library: &Library,
    job: &Job,
    item: &Value,
    request: Value,
) -> Result<Value, Stopped> {
    if let Some(read) = pdf::read(library, job, item, &request).await? {
        return Ok(read);
    }
    let mut read = None;
    let mut call = library.worker.call("readPdf", request).await?;
    while let Answer::Events(events) = call.next().await? {
        for event in events {
            if event["_tag"] == "Text" {
                read = Some(event);
            } else {
                pdf::told(library, job, item, &event).await;
            }
        }
    }
    Ok(read.ok_or_else(|| "the worker finished the PDF without its text".to_string())?)
}

/// The text an item is found by when searched for by meaning.
fn embedding_text(item: &Value) -> String {
    let field = |value: &Value| value.as_str().map(trim).unwrap_or_default().to_string();
    let metadata = &item["metadata"];
    let body = field(&item["body"]);
    let has_body = !body.is_empty();
    let mut parts = vec![field(&item["title"]), field(&item["note"])];
    parts.push(if !has_body {
        field(&item["description"])
    } else if item["bodyFormat"] == "md" {
        trim(&markdown_to_plain_text(&body)).to_string()
    } else {
        body
    });
    parts.push(field(&item["ocrText"]));
    if !has_body {
        parts.push(field(&metadata["text"]));
        if metadata["extractedText"] != metadata["text"] {
            parts.push(field(&metadata["extractedText"]));
        }
    }
    // An imported link's tags, folder and note from the other app.
    let imported = &metadata["imported"];
    for (name, between) in [("tags", ", "), ("folder", " / ")] {
        let values = imported[name].as_array().into_iter().flatten();
        let values: Vec<&str> = values.filter_map(Value::as_str).collect();
        parts.push(values.join(between));
    }
    parts.push(field(&imported["note"]));
    parts.retain(|part| !part.is_empty());
    parts.join("\n\n")
}

async fn embed(library: &Library, job: &Job, item: &Value) -> Result<(), Stopped> {
    let text = embedding_text(item);
    let id = id(item);
    // A new image is embedded before its text is read and again after. Its pixels are the same,
    // so what they gave is kept.
    let seen: i64 = library
        .connection
        .query_row(
            "SELECT COUNT(*) FROM item_embeddings WHERE item_id = ?1 AND kind = 'image' AND model = ?2",
            [id, IMAGE_MODEL],
            |row| row.get(0),
        )
        .map_err(failed)?;
    let pixels = item["kind"] == "image" && seen == 0;
    let total = i64::from(!text.is_empty()) + i64::from(pixels);
    job.progress(library, 0, total, "Loading local Nomic embedding models")?;
    let mut done = 0;
    if !text.is_empty() {
        let embedding = match library.models.document(&text).await? {
            Some(embedding) => embedding,
            None => {
                let request = json!({ "text": text });
                library.worker.ask("embedText", request).await?
            }
        };
        results::store_embedding(library, id, "text", &embedding)?;
        done += 1;
        job.progress(library, done, total, "Text search index ready")?;
    }
    if pixels {
        let image = file(library, &item["localAssetPath"])?;
        let embedding = match library.models.picture(&image).await? {
            Some(embedding) => embedding,
            None => library.worker.ask("embedImage", image).await?,
        };
        results::store_embedding(library, id, "image", &embedding)?;
        job.progress(library, done + 1, total, "Image similarity index ready")?;
    }
    Ok(())
}

/// The card image of an item saved as a file.
async fn draw(library: &Library, item: &Value, how: &str) -> Result<(), Stopped> {
    if !item["thumbnailPath"].is_null() {
        return Ok(());
    }
    let source = file(library, &item["localAssetPath"])?;
    let drawn = match how {
        "imageThumbnail" => match from_picture(&source, small_picture).await {
            Some(small) => small,
            None => match formats::small_drawing(&source).await {
                Value::Null => return Err(Stopped::unreadable()),
                small => small,
            },
        },
        "videoPoster" => system_poster(library, &source).await,
        _ => match pdf::first_page(&source).await {
            Some(page) => page,
            None => library.worker.ask(how, source).await?,
        },
    };
    let id = id(item);
    if drawn.is_null() {
        return Err("no poster available for this video".to_string().into());
    }
    let (kind, sized) = match how {
        "imageThumbnail" => ("image", true),
        "pdfThumbnail" => ("pdf", false),
        _ => ("video", false),
    };
    if results::store_thumbnail(library, id, kind, &drawn, sized).await? && kind == "image" {
        queue_one(library, id, "image_palette")?;
    }
    Ok(())
}

/// The system's own thumbnail of a video, which only the app can ask for, or null without one.
async fn system_poster(library: &Library, video: &Value) -> Value {
    // Linux has no system thumbnailer to borrow from the app.
    if cfg!(target_os = "linux") {
        let frame = first_frame(video["path"].as_str().unwrap_or_default()).await;
        let small = off_thread(move || small_picture(&frame?)).await;
        return small.unwrap_or_default();
    }
    let request = json!({ "path": video["path"], "edge": 512 });
    let Ok(Value::String(png)) = library.app.call("shellThumbnail", request).await else {
        return Value::Null;
    };
    let small = off_thread(move || small_picture(&BASE64_STANDARD.decode(png).ok()?)).await;
    small.unwrap_or_default()
}

/// A video's first frame as a PNG, from the system's FFmpeg when it has one. The limits are those of
/// `packages/jobs/src/video-poster.ts`.
async fn first_frame(video: &str) -> Option<Vec<u8>> {
    const MOST_BYTES: u64 = 1024 * 1024 * 1024;
    let about = std::fs::metadata(video).ok()?;
    if !about.is_file() || about.len() > MOST_BYTES {
        return None;
    }
    let arguments = [
        "-hide_banner -loglevel error -nostdin -threads 1 -max_alloc 67108864",
        "-protocol_whitelist file,pipe",
        "-format_whitelist mov,matroska,webm,avi,mpeg,mpegvideo,asf,ogg -i",
    ];
    let drawn = [
        "-map 0:v:0 -an -sn -dn -frames:v 1",
        "-vf scale=512:512:force_original_aspect_ratio=decrease",
        "-threads 1 -f image2pipe -vcodec png pipe:1",
    ];
    let ran = tokio::process::Command::new("/usr/bin/ffmpeg")
        .args(arguments.iter().flat_map(|line| line.split(' ')))
        .arg(video)
        .args(drawn.iter().flat_map(|line| line.split(' ')))
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let ran = tokio::time::timeout(Duration::from_secs(15), ran).await;
    let ran = ran.ok()?.ok()?;
    ran.status.success().then_some(ran.stdout)
}

/// Pictures read at once. Each is whole in memory while it is made smaller.
static READING: Semaphore = Semaphore::const_new(2);

/// Runs what would hold everything else up. A decoder that panics has made nothing.
async fn off_thread<T: Send + 'static>(
    make: impl FnOnce() -> Option<T> + Send + 'static,
) -> Option<T> {
    let turn = READING.acquire().await.ok()?;
    let made = tokio::task::spawn_blocking(move || {
        // Kept to the end of the work, which outlasts a job that is given up.
        let _turn = turn;
        make()
    });
    let made = made.await.ok().flatten();
    give_memory_back();
    made
}

/// A picture takes tens of megabytes to read, which Linux's allocator would otherwise keep for the
/// next one, however long this service then sits idle.
pub fn give_memory_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: it only returns pages that nothing uses.
    unsafe {
        libc::malloc_trim(0);
    }
}

fn small_picture(bytes: &[u8]) -> Option<Value> {
    if formats::is_drawing(bytes) {
        return None;
    }
    small_of_any(bytes)
}

/// Also of an SVG, so only for a process of its own.
pub fn small_of_any(bytes: &[u8]) -> Option<Value> {
    let small = thumbnail::thumbnail(bytes)?;
    Some(json!({
        "bytes": BASE64_STANDARD.encode(small.bytes),
        "width": small.width,
        "height": small.height,
    }))
}

/// What a book says of itself, and its cover, null without one that can be read.
async fn read_epub(source: Value) -> Result<(Value, Value), Stopped> {
    let path = source["path"].as_str().unwrap_or_default().to_string();
    let read = off_thread(move || {
        let read = std::fs::read(path)
            .map_err(|error| error.to_string())
            .and_then(|bytes| epub::read(&bytes))
            .map(|book| {
                let cover = book.cover.map(|cover| small_picture(&cover));
                (book.about, cover)
            });
        Some(read)
    });
    let (about, cover) = read
        .await
        .ok_or("the EPUB could not be read".to_string())??;
    let cover = match cover {
        Some(Some(cover)) => cover,
        _ => Value::Null,
    };
    Ok((about, cover))
}

/// Makes something of a picture here, or `None` when only the worker might be able to read it.
async fn from_picture(
    source: &Value,
    make: impl FnOnce(&[u8]) -> Option<Value> + Send + 'static,
) -> Option<Value> {
    let path = source["path"].as_str()?.to_string();
    off_thread(move || make(&std::fs::read(path).ok()?)).await
}

async fn palette(library: &Library, item: &Value) -> Result<(), Stopped> {
    if item["kind"] != "image" && item["kind"] != "book" {
        return Ok(());
    }
    if item["thumbnailPath"].is_null() {
        return Err("image thumbnail is not ready".to_string().into());
    }
    let thumbnail = file(library, &item["thumbnailPath"])?;
    let colors = from_picture(&thumbnail, thumbnail::colors).await;
    let colors = colors.ok_or_else(Stopped::unreadable)?;
    Ok(results::store_palette(library, id(item), &colors)?)
}

/// A picture's bytes, or `None` when the answer was no picture or a lasting refusal. Only a
/// failure that may pass counts as `missed`: the job stores what arrived and then fails, so its
/// retry fetches only the rest.
async fn fetch(
    library: &Library,
    url: &str,
    purpose: &Purpose<'_>,
    missed: &Cell<u32>,
) -> Option<Vec<u8>> {
    match library.internet.picture(url, purpose).await {
        Ok(found) => found,
        Err(Stopped::Failed {
            permanent: true, ..
        }) => None,
        Err(_) => {
            missed.set(missed.get() + 1);
            None
        }
    }
}

async fn post_pictures(library: &Library, item: &Value) -> Result<(), Stopped> {
    let Some(post) = crate::cards::x_post(&item["metadata"]) else {
        return Ok(());
    };
    let missed = Cell::new(0);
    let mut arrived = Vec::new();
    for (slot, url) in pictures::of_post(&post) {
        if let Some(bytes) = fetch(library, &url, &download::POST, &missed).await {
            let slot = Some(slot);
            arrived.push(Picture { slot, url, bytes });
        }
    }
    results::store_post_pictures(library, id(item), arrived).await?;
    match missed.get() {
        0 => Ok(()),
        missed => Err(format!("{missed} post pictures could not be downloaded").into()),
    }
}

/// A saved page's pictures, so its card and reader survive the page going away.
async fn page_pictures(library: &Library, item: &Value) -> Result<(), Stopped> {
    if crate::cards::x_post(&item["metadata"]).is_some() {
        return Ok(());
    }
    let pending = pictures::missing_from_page(&item["metadata"]);
    let missed = Cell::new(0);
    let next = Cell::new(0);
    let answers = RefCell::new(vec![None; pending.len()]);
    let some = || async {
        loop {
            let index = next.replace(next.get() + 1);
            let Some(url) = pending.get(index) else {
                return;
            };
            let answer = fetch(library, url, &download::PAGE, &missed).await;
            answers.borrow_mut()[index] = answer;
        }
    };
    tokio::join!(some(), some(), some(), some());
    // One that does not fit the item's share keeps its remote address.
    let used = item["metadata"]["localImageBytes"]
        .as_u64()
        .unwrap_or_default();
    let mut room = MOST_PAGE_PICTURE_BYTES.saturating_sub(used);
    let mut arrived = Vec::new();
    for (url, answer) in pending.into_iter().zip(answers.into_inner()) {
        let Some(bytes) = answer else {
            continue;
        };
        if bytes.len() as u64 <= room {
            room -= bytes.len() as u64;
            arrived.push(Picture {
                slot: None,
                url,
                bytes,
            });
        }
    }
    results::store_page_pictures(library, id(item), arrived).await?;
    match missed.get() {
        0 => Ok(()),
        missed => Err(format!("{missed} page pictures could not be downloaded").into()),
    }
}

/// A book's cover: the one inside its EPUB, else the page's own pictures, else Open Library's for
/// its ISBN. Finding none leaves the drawn one, quietly.
async fn book_cover(library: &Library, job: &Job, mut book: Value) -> Result<(), Stopped> {
    if !book["thumbnailPath"].is_null() {
        return Ok(());
    }
    let keep = |cover: Value| async move {
        if results::store_thumbnail(library, &job.item_id, "book", &cover, true).await? {
            queue_one(library, &job.item_id, "image_palette")?;
        }
        Ok::<_, Stopped>(())
    };
    if non_empty(book["localAssetPath"].as_str()).is_some() {
        let source = file(library, &book["localAssetPath"])?;
        let (epub, cover) = read_epub(source).await?;
        results::apply_epub(library, &job.item_id, &epub)?;
        if !cover.is_null() {
            return keep(cover).await;
        }
        book = item(library, job)?;
        of_kind(&book, "book")?;
    }
    let about = &book["metadata"]["book"];
    let own = about["coverUrls"].as_array().into_iter().flatten();
    let known = about["isbn"]
        .as_str()
        .map(|isbn| format!("https://covers.openlibrary.org/b/isbn/{isbn}-L.jpg?default=false"));
    let missed = Cell::new(0);
    for url in own
        .filter_map(|url| url.as_str().map(String::from))
        .chain(known)
    {
        let Some(bytes) = fetch(library, &url, &download::COVER, &missed).await else {
            continue;
        };
        let Some(cover) = off_thread(move || small_picture(&bytes)).await else {
            continue;
        };
        let side = |name: &str| cover[name].as_f64().unwrap_or_default();
        // Anything wider is a banner.
        if side("width") > 0.0 && side("height") / side("width") >= 1.2 {
            return keep(cover).await;
        }
    }
    match missed.get() {
        0 => Ok(()),
        _ => Err("the book cover could not be downloaded".to_string().into()),
    }
}
