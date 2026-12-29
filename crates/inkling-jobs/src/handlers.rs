use crate::files::{self, FileError, THUMBNAIL_NAME};
use inkling_ai::Embedder;
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_db::repo::MAX_METADATA_JSON_BYTES;
use inkling_fetch::{FetchOptions, FetchedDocument, MAX_MEDIA_BYTES, SafeFetcher, fetch_url};
use inkling_ocr::{OcrEngine, OcrError, read_text};
use inkling_protocol::rpc::UpdateItemInput;
use inkling_protocol::{ItemKind, ItemRecord, Job, job_kind};
use serde_json::{Map, Value};
use std::sync::Arc;
use thiserror::Error;

const DEFAULT_MAX_ATTEMPTS: u32 = 3;

#[derive(Debug, Error)]
pub enum JobExecError {
    #[error("database error: {0}")]
    Db(#[from] inkling_db::DbError),
    #[error("fetch error: {0}")]
    Fetch(#[from] inkling_fetch::FetchError),
    #[error("media error: {0}")]
    Media(#[from] inkling_media::MediaError),
    #[error("pdf error: {0}")]
    Pdf(#[from] inkling_pdf::PdfError),
    #[error("epub error: {0}")]
    Epub(#[from] inkling_epub::EpubError),
    #[error("ocr error: {0}")]
    Ocr(#[from] OcrError),
    #[error("file error: {0}")]
    File(#[from] FileError),
    #[error("asset path error: {0}")]
    Path(#[from] inkling_core::PathError),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("item `{0}` not found")]
    ItemNotFound(String),
}

impl JobExecError {
    /// True when the job never started for want of a model, so it has not failed.
    #[must_use]
    pub const fn is_waiting_for_model(&self) -> bool {
        matches!(self, Self::Ocr(OcrError::Unavailable(_)))
    }
}

/// Shared execution context passed to every background job handler.
pub struct JobContext {
    pub db: Arc<LibraryDb>,
    pub paths: Arc<LibraryPaths>,
    pub embedder: Arc<dyn Embedder>,
    pub ocr: Arc<dyn OcrEngine>,
    pub fetch_options: FetchOptions,
}

impl std::fmt::Debug for JobContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JobContext").finish_non_exhaustive()
    }
}

/// Dispatches a claimed persisted job to its typed handler.
///
/// # Errors
/// Returns [`JobExecError`] so the runner can record failure and schedule retry backoff.
pub async fn execute_job(ctx: &JobContext, job: &Job) -> Result<(), JobExecError> {
    match job.kind.as_str() {
        job_kind::EXTRACT_URL => handle_extract_url(ctx, &job.item_id).await,
        job_kind::PROCESS_IMAGE => handle_process_image(ctx, &job.item_id).await,
        job_kind::EXTRACT_PDF => handle_extract_pdf(ctx, &job.item_id).await,
        job_kind::EXTRACT_EPUB => handle_extract_epub(ctx, &job.item_id).await,
        job_kind::OCR_IMAGE | job_kind::OCR_PDF => {
            read_item_text(&ctx.db, &ctx.paths, &ctx.ocr, &job.item_id)
                .await
                .map(drop)
        }
        // Queued by earlier versions. The indexer embeds every item that needs it.
        "embed-item" => Ok(()),
        other => {
            tracing::debug!(job_id = %job.id, kind = other, "ignoring unknown job kind");
            Ok(())
        }
    }
}

fn title_is_empty(title: Option<&str>) -> bool {
    title.is_none_or(|t| t.trim().is_empty())
}

fn no_changes(id: &str) -> UpdateItemInput {
    UpdateItemInput {
        id: id.to_owned(),
        title: None,
        description: None,
        body: None,
        body_format: None,
        note: None,
        source_url: None,
        source_label: None,
        local_asset_path: None,
        thumbnail_path: None,
        metadata: None,
        metadata_patch: None,
    }
}

async fn load_item(db: &LibraryDb, item_id: &str) -> Result<ItemRecord, JobExecError> {
    db.get_item(item_id)
        .await?
        .ok_or_else(|| JobExecError::ItemNotFound(item_id.to_owned()))
}

/// The bytes of the item's own file, if it has one.
async fn item_file(
    paths: &LibraryPaths,
    item: &ItemRecord,
) -> Result<Option<Vec<u8>>, JobExecError> {
    let Some(rel) = item.detail.local_asset_path.as_deref() else {
        return Ok(None);
    };
    let path = paths.resolve_existing_asset(rel)?;
    Ok(Some(tokio::fs::read(&path).await?))
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, JobExecError> {
    Ok(tokio::task::spawn_blocking(work)
        .await
        .map_err(|err| std::io::Error::other(err.to_string()))?)
}

async fn handle_extract_url(ctx: &JobContext, item_id: &str) -> Result<(), JobExecError> {
    let item = load_item(&ctx.db, item_id).await?;
    let Some(url) = item.detail.source_url.as_deref() else {
        return Ok(());
    };
    // Room for a linked picture or PDF. A page is bounded again by its extractor.
    let options = FetchOptions {
        max_bytes: MAX_MEDIA_BYTES,
        ..ctx.fetch_options.clone()
    };
    let doc = fetch_url(url, &options).await?;
    let media_type = doc
        .content_type
        .as_deref()
        .and_then(inkling_fetch::parse_content_type)
        .unwrap_or_default();
    match media_type.as_str() {
        "application/pdf" => keep_linked_file(ctx, &item, &doc, ItemKind::Pdf, &media_type).await,
        "image/svg+xml" => Ok(()),
        image if image.starts_with("image/") => {
            keep_linked_file(ctx, &item, &doc, ItemKind::Image, &media_type).await
        }
        "" => read_page(ctx, &item, &doc).await,
        page if page.starts_with("text/") || page.ends_with("html") || page.ends_with("xml") => {
            read_page(ctx, &item, &doc).await
        }
        // Nothing here to read; the card keeps its title and address.
        _ => Ok(()),
    }
}

/// A link to a picture or a PDF is kept as that file, so it is read like an added one.
async fn keep_linked_file(
    ctx: &JobContext,
    item: &ItemRecord,
    doc: &FetchedDocument,
    kind: ItemKind,
    media_type: &str,
) -> Result<(), JobExecError> {
    let id = &item.detail.id;
    let linked = url::Url::parse(&doc.final_url).ok();
    let mut name = linked
        .as_ref()
        .and_then(|url| url.path_segments()?.next_back())
        .map_or_else(|| "file".to_owned(), files::asset_name);
    if files::file_kind(None, None, &name) != kind {
        let extension = match media_type {
            "application/pdf" => "pdf",
            "image/jpeg" => "jpg",
            other => other.strip_prefix("image/").unwrap_or("img"),
        };
        name = files::asset_name(&format!("{name}.{extension}"));
    }
    let rel = files::write_asset(&ctx.paths, id, &name, &doc.bytes).await?;
    let metadata = files::file_metadata(kind, &name, Some(media_type), &doc.bytes);
    if title_is_empty(item.detail.title.as_deref()) {
        ctx.db
            .update_item(UpdateItemInput {
                title: Some(name),
                ..no_changes(id)
            })
            .await?;
    }
    ctx.db.set_item_file(id, kind, &rel, metadata).await?;
    Ok(())
}

async fn read_page(
    ctx: &JobContext,
    item: &ItemRecord,
    doc: &FetchedDocument,
) -> Result<(), JobExecError> {
    let id = &item.detail.id;
    let html = doc.text_lossy();
    let parsed_url = url::Url::parse(&doc.final_url).ok();
    let extracted =
        blocking(move || inkling_ingest::extract_document(&html, parsed_url.as_ref())).await?;

    // Quiet intelligence: preserve any title the user explicitly supplied.
    let title = if title_is_empty(item.detail.title.as_deref()) {
        extracted.title
    } else {
        None
    };

    let mut metadata = Map::new();
    // A video or post page has no article in it, only the site around it.
    if extracted.kind == ItemKind::Article
        && let Some(html) = extracted.article_html
        && html.len() <= MAX_METADATA_JSON_BYTES / 2
    {
        metadata.insert("articleHtml".to_owned(), html.into());
        metadata.insert(
            "readingMinutes".to_owned(),
            extracted.reading_minutes.into(),
        );
    }
    if let Some(author) = extracted.author {
        metadata.insert("author".to_owned(), author.into());
    }
    if let Some(published) = extracted.published_date {
        metadata.insert("publishedDate".to_owned(), published.into());
    }
    let lead = extracted.lead_image_url;
    if let Some(lead) = &lead {
        metadata.insert(
            "imageUrls".to_owned(),
            Value::Array(vec![lead.as_str().into()]),
        );
    }

    ctx.db
        .update_item(UpdateItemInput {
            title,
            description: extracted.description,
            body: (!extracted.plain_text.is_empty()).then_some(extracted.plain_text),
            source_url: Some(doc.final_url.clone()),
            metadata_patch: Some(metadata),
            ..no_changes(id)
        })
        .await?;

    // The page's picture is kept, so the card survives the page going away.
    if item.detail.thumbnail_path.is_none()
        && let Some(lead) = lead
        && let Err(error) = keep_lead_image(ctx, id, &lead).await
    {
        tracing::debug!(item_id = %id, %error, "page picture could not be kept");
    }
    Ok(())
}

async fn keep_lead_image(ctx: &JobContext, item_id: &str, url: &str) -> Result<(), JobExecError> {
    let picture = SafeFetcher::new(ctx.fetch_options.clone())
        .with_max_bytes(MAX_MEDIA_BYTES)
        .with_allowed_content_types(vec!["image/*".to_owned()])
        .fetch(url)
        .await?;
    keep_picture(ctx, item_id, picture.bytes).await
}

/// Draws `bytes` as the item's thumbnail and keeps the picture's shape with it.
async fn keep_picture(ctx: &JobContext, item_id: &str, bytes: Vec<u8>) -> Result<(), JobExecError> {
    let thumb = blocking(move || {
        inkling_media::generate_thumbnail(&bytes, inkling_media::DEFAULT_THUMBNAIL_MAX_EDGE)
    })
    .await??;
    let rel = files::write_asset(&ctx.paths, item_id, THUMBNAIL_NAME, &thumb.bytes).await?;
    let mut metadata = Map::new();
    metadata.insert("mediaWidth".to_owned(), thumb.source_width.into());
    metadata.insert("mediaHeight".to_owned(), thumb.source_height.into());
    ctx.db
        .update_item(UpdateItemInput {
            thumbnail_path: Some(rel),
            metadata_patch: Some(metadata),
            ..no_changes(item_id)
        })
        .await?;
    Ok(())
}

async fn handle_process_image(ctx: &JobContext, item_id: &str) -> Result<(), JobExecError> {
    let item = load_item(&ctx.db, item_id).await?;
    let Some(bytes) = item_file(&ctx.paths, &item).await? else {
        return Ok(());
    };
    let drawn = blocking(move || {
        let decoded = inkling_media::decode_image_checked(&bytes)?;
        let thumb = inkling_media::resize_to_thumbnail(
            &decoded,
            inkling_media::DEFAULT_THUMBNAIL_MAX_EDGE,
        )?;
        let (_swatches, coverages) = inkling_media::analyze_colors(&decoded, 0);
        Ok::<_, inkling_media::MediaError>((thumb, coverages))
    })
    .await?;
    let (thumb, coverages) = match drawn {
        Ok(drawn) => drawn,
        // A format we cannot draw (AVIF, HEIC) is still a saved file, not a failed one.
        Err(inkling_media::MediaError::Image(image::ImageError::Unsupported(_))) => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    let rel = files::write_asset(&ctx.paths, item_id, THUMBNAIL_NAME, &thumb.bytes).await?;
    for cov in coverages {
        ctx.db
            .upsert_item_color(item_id, cov.family, cov.coverage)
            .await?;
    }
    ctx.db
        .update_item(UpdateItemInput {
            thumbnail_path: Some(rel),
            ..no_changes(item_id)
        })
        .await?;
    Ok(())
}

async fn parse_pdf(bytes: Vec<u8>) -> Result<inkling_pdf::ExtractedPdf, JobExecError> {
    Ok(blocking(move || inkling_pdf::extract_pdf(&bytes)).await??)
}

/// Stores a PDF's own text at once. Scanned pages wait in the OCR queue.
async fn handle_extract_pdf(ctx: &JobContext, item_id: &str) -> Result<(), JobExecError> {
    let item = load_item(&ctx.db, item_id).await?;
    let Some(bytes) = item_file(&ctx.paths, &item).await? else {
        return Ok(());
    };
    let extracted = parse_pdf(bytes).await?;
    let mut metadata = Map::new();
    metadata.insert(
        "pdfPageCount".to_owned(),
        extracted.metadata.page_count.into(),
    );
    ctx.db
        .update_item(UpdateItemInput {
            title: title_is_empty(item.detail.title.as_deref())
                .then_some(extracted.metadata.title)
                .flatten(),
            metadata_patch: Some(metadata),
            ..no_changes(item_id)
        })
        .await?;
    if !extracted.text.is_empty() {
        ctx.db.set_ocr_text(item_id, extracted.text).await?;
    }
    if !extracted.scanned_pages.is_empty() {
        ctx.db
            .enqueue_job(item_id, job_kind::OCR_PDF, DEFAULT_MAX_ATTEMPTS)
            .await?;
    }
    Ok(())
}

async fn read_picture(ocr: &Arc<dyn OcrEngine>, bytes: Vec<u8>) -> Result<String, JobExecError> {
    match read_text(Arc::clone(ocr), bytes).await {
        Ok(text) => Ok(text),
        Err(error) if error.is_unreadable() => {
            tracing::debug!(%error, "picture cannot be read");
            Ok(String::new())
        }
        Err(error) => Err(error.into()),
    }
}

/// Reads the text in an item's picture or PDF, stores it and returns it.
///
/// # Errors
/// Returns [`JobExecError`] if the item or its file is missing, or the OCR model
/// cannot be fetched.
pub async fn read_item_text(
    db: &LibraryDb,
    paths: &LibraryPaths,
    ocr: &Arc<dyn OcrEngine>,
    item_id: &str,
) -> Result<String, JobExecError> {
    let item = load_item(db, item_id).await?;
    let kind = ItemKind::parse(&item.detail.kind);
    if !matches!(kind, Some(ItemKind::Image | ItemKind::Pdf)) {
        return Ok(String::new());
    }
    let Some(bytes) = item_file(paths, &item).await? else {
        return Ok(String::new());
    };
    let text = if kind == Some(ItemKind::Pdf) {
        let extracted = parse_pdf(bytes).await?;
        let mut text = extracted.text;
        for page in extracted.scanned_pages {
            if text.len() >= inkling_pdf::MAX_PDF_CHARS {
                break;
            }
            let read = read_picture(ocr, page).await?;
            if !read.is_empty() {
                if !text.is_empty() {
                    text.push_str("\n\n");
                }
                text.push_str(&read);
            }
        }
        text
    } else {
        read_picture(ocr, bytes).await?
    };
    if !text.is_empty() {
        db.set_ocr_text(item_id, text.clone()).await?;
    }
    Ok(text)
}

async fn handle_extract_epub(ctx: &JobContext, item_id: &str) -> Result<(), JobExecError> {
    let item = load_item(&ctx.db, item_id).await?;
    let Some(bytes) = item_file(&ctx.paths, &item).await? else {
        return Ok(());
    };
    let extracted = blocking(move || inkling_epub::extract_epub(&bytes)).await??;
    let title = if title_is_empty(item.detail.title.as_deref()) {
        extracted.metadata.title
    } else {
        None
    };
    let mut metadata = Map::new();
    if let Some(author) = extracted.metadata.author {
        metadata.insert("author".to_owned(), author.into());
    }
    ctx.db
        .update_item(UpdateItemInput {
            title,
            description: extracted.metadata.description,
            body: (!extracted.text.is_empty()).then_some(extracted.text),
            metadata_patch: Some(metadata),
            ..no_changes(item_id)
        })
        .await?;
    // A cover that cannot be drawn leaves the book its words and the drawn cover.
    if item.detail.thumbnail_path.is_none()
        && let Some(cover) = extracted.cover
        && let Err(error) = keep_picture(ctx, item_id, cover.bytes).await
    {
        tracing::debug!(item_id, %error, "book cover could not be kept");
    }
    Ok(())
}
