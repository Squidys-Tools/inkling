use crate::files::{self, FileError, THUMBNAIL_NAME};
use inkling_ai::Embedder;
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_db::repo::MAX_METADATA_JSON_BYTES;
use inkling_fetch::{
    FetchError, FetchOptions, FetchedDocument, MAX_MEDIA_BYTES, SafeFetcher, fetch_url,
};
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
        job_kind::ARTICLE_IMAGES => handle_article_images(ctx, &job.item_id).await,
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
    // The address alone says this much, so the card is right even if the page never loads.
    if let Ok(address) = url::Url::parse(url) {
        keep_link_kind(ctx, item_id, inkling_ingest::classify_url(&address)).await?;
    }
    // A post's page is a shell to a signed-out visitor; its embed has the words.
    if let Some(post) = inkling_ingest::parse_x_post(url)
        && keep_x_post(ctx, &item, &post).await?
    {
        return Ok(());
    }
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

/// Every link is saved as an article. A video, a post or a book gets its own card; a
/// linked picture or PDF gets its kind once the file is here.
async fn keep_link_kind(
    ctx: &JobContext,
    item_id: &str,
    kind: ItemKind,
) -> Result<(), JobExecError> {
    if matches!(kind, ItemKind::Video | ItemKind::Post | ItemKind::Book) {
        ctx.db.set_link_kind(item_id, kind).await?;
    }
    Ok(())
}

/// Keeps who wrote a post on X and what it says. False when X has nothing to say about it,
/// such as a deleted or private post, so the link is read like any other page.
async fn keep_x_post(
    ctx: &JobContext,
    item: &ItemRecord,
    post: &inkling_ingest::XPostLink,
) -> Result<bool, JobExecError> {
    let endpoint = inkling_ingest::x_post_oembed_url(post);
    let answer = match fetch_url(&endpoint, &ctx.fetch_options).await {
        Ok(answer) => answer,
        // Trying again later helps a busy server, not a missing post.
        Err(FetchError::HttpStatus { status }) if (400..500).contains(&status) && status != 429 => {
            return Ok(false);
        }
        Err(error) => return Err(error.into()),
    };
    let Some(read) = inkling_ingest::read_x_post(post, &answer.bytes) else {
        return Ok(false);
    };
    let page = read_post_page(ctx, post).await;
    let social = keep_post_words(ctx, item, post, read, &page).await?;
    keep_post_pictures(ctx, item, social, &page).await?;
    Ok(true)
}

/// Copies the pictures of the post, of the one it quotes, of its author and of its link
/// preview into the library, and records them in `social` for the card. The first of the
/// post's own also stands for it. The card does without a picture that cannot be kept.
async fn keep_post_pictures(
    ctx: &JobContext,
    item: &ItemRecord,
    mut social: Map<String, Value>,
    page: &inkling_ingest::XPostPage,
) -> Result<(), JobExecError> {
    let id = &item.detail.id;
    let quoted = page.quote.as_ref().map_or(&[][..], |quote| &quote.pictures);
    let mut own = Vec::new();
    let mut theirs = Vec::new();
    let mut stands = item.detail.thumbnail_path.is_some();
    for (name, pictures, kept) in [
        ("x-media", page.pictures.as_slice(), &mut own),
        ("x-quote-media", quoted, &mut theirs),
    ] {
        for (at, picture) in pictures.iter().enumerate() {
            let file = format!("{name}-{at}.png");
            let Some((path, bytes)) = copy_post_picture(ctx, id, &picture.url, &file).await else {
                continue;
            };
            kept.push(serde_json::json!({ "kind": picture.kind.as_str(), "path": path }));
            if !stands && name == "x-media" {
                match keep_picture(ctx, id, bytes).await {
                    Ok(()) => stands = true,
                    Err(error) => {
                        tracing::debug!(item_id = %id, %error, "post picture could not be drawn");
                    }
                }
            }
        }
    }
    let mut changed = !own.is_empty() || !theirs.is_empty();
    if !own.is_empty() {
        social.insert("media".to_owned(), own.into());
    }
    if !theirs.is_empty()
        && let Some(quote) = social.get_mut("quote")
    {
        quote["media"] = theirs.into();
    }
    if let Some(url) = &page.avatar
        && let Some((path, _)) = copy_post_picture(ctx, id, url, "x-avatar.png").await
    {
        social.insert("avatarPath".to_owned(), path.into());
        changed = true;
    }
    if let Some(url) = page.link.as_ref().and_then(|link| link.picture.as_ref())
        && let Some((path, _)) = copy_post_picture(ctx, id, url, "x-card.png").await
        && let Some(link) = social.get_mut("linkCard")
    {
        link["imagePath"] = path.into();
        changed = true;
    }
    if !changed {
        return Ok(());
    }
    let mut metadata = Map::new();
    metadata.insert("social".to_owned(), social.into());
    ctx.db
        .update_item(UpdateItemInput {
            metadata_patch: Some(metadata),
            ..no_changes(id)
        })
        .await?;
    Ok(())
}

/// Copies the picture at `url` into the item's folder as `file`, and gives its path and the
/// bytes it came as.
async fn copy_post_picture(
    ctx: &JobContext,
    id: &str,
    url: &str,
    file: &str,
) -> Option<(String, Vec<u8>)> {
    let copy = async {
        let bytes = fetch_picture(ctx, url).await?;
        let (bytes, drawn) = blocking(move || {
            let drawn = inkling_media::generate_thumbnail(
                &bytes,
                inkling_media::DEFAULT_THUMBNAIL_MAX_EDGE,
            );
            (bytes, drawn)
        })
        .await?;
        let path = files::write_asset(&ctx.paths, id, file, &drawn?.bytes).await?;
        Ok::<_, JobExecError>((path, bytes))
    };
    copy.await
        .inspect_err(|error| {
            tracing::debug!(item_id = %id, %error, "post picture could not be kept");
        })
        .ok()
}

/// What the post's own page shows that its embed does not. X does not always serve that
/// page, and the post is kept without these then.
async fn read_post_page(
    ctx: &JobContext,
    post: &inkling_ingest::XPostLink,
) -> inkling_ingest::XPostPage {
    let options = FetchOptions {
        user_agent: inkling_ingest::X_PAGE_USER_AGENT.to_owned(),
        ..ctx.fetch_options.clone()
    };
    for url in inkling_ingest::x_post_page_urls(post) {
        let Ok(page) = fetch_url(&url, &options).await else {
            continue;
        };
        let read =
            inkling_ingest::read_x_post_page(&String::from_utf8_lossy(&page.bytes), &post.id);
        if read != inkling_ingest::XPostPage::default() {
            return read;
        }
    }
    inkling_ingest::XPostPage::default()
}

/// The post's words with those of the post it quotes and its poll's choices under them, which
/// is what an opened post shows and search reads.
fn post_text(words: &str, page: &inkling_ingest::XPostPage) -> String {
    let mut parts = vec![words.to_owned()];
    if let Some(quote) = &page.quote {
        let who = match (&quote.author_name, &quote.author_handle) {
            (Some(name), Some(handle)) => format!("{name} (@{handle})"),
            (Some(name), None) => name.clone(),
            (None, Some(handle)) => format!("@{handle}"),
            (None, None) => "a post".to_owned(),
        };
        parts.push(format!("Quoting {who}:\n{}", quote.text));
    }
    if let Some(link) = &page.link {
        let said = [link.title.as_deref(), link.description.as_deref()];
        let mut lines: Vec<&str> = said.into_iter().flatten().collect();
        lines.push(&link.url);
        parts.push(format!("Link:\n{}", lines.join("\n")));
    }
    if !page.poll.is_empty() {
        let choices: Vec<String> = page
            .poll
            .iter()
            .map(|choice| format!("- {}", choice.label))
            .collect();
        parts.push(format!("Poll:\n{}", choices.join("\n")));
    }
    parts.retain(|part| !part.is_empty());
    parts.join("\n\n")
}

/// What the card draws beside the post's words and pictures.
fn add_post_extras(social: &mut Map<String, Value>, page: &inkling_ingest::XPostPage) {
    if let Some(quote) = &page.quote {
        let pictures = social.get("quote").and_then(|q| q.get("media")).cloned();
        let mut kept = serde_json::json!({
            "authorName": quote.author_name,
            "authorHandle": quote.author_handle,
            "text": quote.text,
        });
        if let Some(verified) = quote.verified {
            kept["verified"] = verified.into();
        }
        if let Some(pictures) = pictures {
            kept["media"] = pictures;
        }
        social.insert("quote".to_owned(), kept);
    }
    if let Some(verified) = page.verified {
        social.insert("verified".to_owned(), verified.into());
    }
    if page.square_avatar {
        social.insert("squareAvatar".to_owned(), true.into());
    }
    if let Some(handle) = &page.reply_to {
        social.insert(
            "replyTo".to_owned(),
            serde_json::json!({ "handle": handle }),
        );
    }
    if let Some(link) = &page.link {
        let picture = social
            .get("linkCard")
            .and_then(|l| l.get("imagePath"))
            .cloned();
        let mut kept = serde_json::json!({
            "url": link.url,
            "domain": link.domain,
            "title": link.title,
            "description": link.description,
            "large": link.large,
        });
        if let Some(picture) = picture {
            kept["imagePath"] = picture;
        }
        social.insert("linkCard".to_owned(), kept);
    }
    if !page.poll.is_empty() {
        let choices: Vec<Value> = page
            .poll
            .iter()
            .map(|choice| serde_json::json!({ "label": choice.label, "votes": choice.votes }))
            .collect();
        social.insert("poll".to_owned(), choices.into());
    }
}

async fn keep_post_words(
    ctx: &JobContext,
    item: &ItemRecord,
    post: &inkling_ingest::XPostLink,
    read: inkling_ingest::XPost,
    page: &inkling_ingest::XPostPage,
) -> Result<Map<String, Value>, JobExecError> {
    let title = title_is_empty(item.detail.title.as_deref()).then(|| {
        read.author_name
            .as_ref()
            .map_or_else(|| "X post".to_owned(), |name| format!("{name}'s post"))
    });
    // What an earlier read or an import kept of this post stays, as X may not show it again.
    let mut social = item
        .detail
        .metadata
        .get("social")
        .and_then(Value::as_object)
        .filter(|kept| kept.get("postId").and_then(Value::as_str) == Some(post.id.as_str()))
        .cloned()
        .unwrap_or_default();
    social.insert("provider".to_owned(), "x".into());
    social.insert("postUrl".to_owned(), post.url.clone().into());
    social.insert("postId".to_owned(), post.id.clone().into());
    social.insert("text".to_owned(), read.text.clone().into());
    let mut metadata = Map::new();
    for (key, value) in [
        ("authorName", read.author_name.clone()),
        ("authorHandle", read.author_handle),
        ("authorUrl", read.author_url),
        ("publishedDate", read.published_date.clone()),
    ] {
        if let Some(value) = value {
            social.insert(key.to_owned(), value.into());
        }
    }
    add_post_extras(&mut social, page);
    metadata.insert("social".to_owned(), social.clone().into());
    if let Some(author) = read.author_name {
        metadata.insert("author".to_owned(), author.into());
    }
    if let Some(published) = read.published_date {
        metadata.insert("publishedDate".to_owned(), published.into());
    }
    let body = Some(post_text(&read.text, page)).filter(|text| !text.is_empty());
    let words = (!read.text.is_empty()).then_some(read.text);
    ctx.db
        .update_item(UpdateItemInput {
            title,
            description: words,
            body,
            metadata_patch: Some(metadata),
            ..no_changes(&item.detail.id)
        })
        .await?;
    Ok(social)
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

    // A shortened link says what it is only where it lands.
    keep_link_kind(ctx, id, extracted.kind).await?;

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
    let mut book = extracted.book;
    let book_author = book.as_mut().and_then(|book| book.author.take());
    if let Some(author) = book_author.or(extracted.author) {
        metadata.insert("author".to_owned(), author.into());
    }
    if let Some(isbn) = book.as_ref().and_then(|book| book.isbn.clone()) {
        metadata.insert("isbn".to_owned(), isbn.into());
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

    let pictured = metadata
        .get("articleHtml")
        .and_then(Value::as_str)
        .is_some_and(|html| html.contains("<img"));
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
    // The reader shows the page's pictures once they are copied, which need not hold up
    // the card.
    if pictured {
        ctx.db
            .enqueue_job(id, job_kind::ARTICLE_IMAGES, DEFAULT_MAX_ATTEMPTS)
            .await?;
    }

    // The page's picture is kept, so the card survives the page going away. A book's is
    // its cover.
    if let Some(book) = book {
        if item.detail.thumbnail_path.is_none() {
            keep_book_cover(ctx, id, book).await;
        }
    } else if item.detail.thumbnail_path.is_none()
        && let Some(lead) = lead
        && let Err(error) = keep_lead_image(ctx, id, &lead).await
    {
        tracing::debug!(item_id = %id, %error, "page picture could not be kept");
    }
    Ok(())
}

/// The first of the page's pictures that is shaped like a cover, else Open Library's for
/// the ISBN. With none, the card draws one.
async fn keep_book_cover(ctx: &JobContext, item_id: &str, book: inkling_ingest::PageBook) {
    let looked_up = book
        .isbn
        .as_deref()
        .map(inkling_ingest::open_library_cover_url);
    for url in book.covers.into_iter().chain(looked_up) {
        let kept = async {
            let bytes = fetch_picture(ctx, &url).await?;
            let (width, height) = inkling_media::oriented_dimensions(&bytes)?;
            if !inkling_ingest::is_cover_shape(width, height) {
                return Ok(false);
            }
            keep_picture(ctx, item_id, bytes).await?;
            Ok::<_, JobExecError>(true)
        };
        match kept.await {
            Ok(true) => return,
            Ok(false) => {}
            Err(error) => tracing::debug!(item_id, %error, "book cover could not be kept"),
        }
    }
}

async fn fetch_picture(ctx: &JobContext, url: &str) -> Result<Vec<u8>, JobExecError> {
    let picture = SafeFetcher::new(ctx.fetch_options.clone())
        .with_max_bytes(MAX_MEDIA_BYTES)
        .with_allowed_content_types(vec!["image/*".to_owned()])
        .fetch(url)
        .await?;
    Ok(picture.bytes)
}

async fn keep_lead_image(ctx: &JobContext, item_id: &str, url: &str) -> Result<(), JobExecError> {
    let bytes = fetch_picture(ctx, url).await?;
    keep_picture(ctx, item_id, bytes).await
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

/// As many of an article's pictures as are kept, how big each may be, and all of them.
const MAX_ARTICLE_PICTURES: usize = 24;
const MAX_ARTICLE_PICTURE_BYTES: usize = 5 * 1024 * 1024;
const MAX_ARTICLE_PICTURES_BYTES: usize = 40 * 1024 * 1024;

/// Copies the pictures of a saved article into its folder, so the reader still shows them
/// offline or after the page is gone. A picture that cannot be kept is left out.
async fn handle_article_images(ctx: &JobContext, item_id: &str) -> Result<(), JobExecError> {
    let item = load_item(&ctx.db, item_id).await?;
    let Some(html) = ctx.db.get_article_html(item_id).await? else {
        return Ok(());
    };
    let urls = blocking(move || inkling_ingest::article_image_urls(&html)).await?;
    let mut kept = item
        .detail
        .metadata
        .get("localImages")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let held = kept.len();
    let mut room = MAX_ARTICLE_PICTURES_BYTES;
    for (at, url) in urls.iter().take(MAX_ARTICLE_PICTURES).enumerate() {
        if kept.contains_key(url) {
            continue;
        }
        let copy = async {
            let bytes = fetch_picture(ctx, url).await?;
            if bytes.len() > MAX_ARTICLE_PICTURE_BYTES.min(room) {
                return Ok(None);
            }
            let (bytes, ending) = blocking(move || {
                let ending = picture_ending(&bytes);
                (bytes, ending)
            })
            .await?;
            let Some(ending) = ending else {
                return Ok(None);
            };
            let name = format!("article-{at}.{ending}");
            let path = files::write_asset(&ctx.paths, item_id, &name, &bytes).await?;
            Ok::<_, JobExecError>(Some((path, bytes.len())))
        };
        match copy.await {
            Ok(Some((path, size))) => {
                room -= size;
                kept.insert(url.clone(), path.into());
            }
            Ok(None) => {}
            Err(error) => tracing::debug!(item_id, %error, "page picture could not be kept"),
        }
    }
    if kept.len() > held {
        let mut metadata = Map::new();
        metadata.insert("localImages".to_owned(), kept.into());
        ctx.db
            .update_item(UpdateItemInput {
                metadata_patch: Some(metadata),
                ..no_changes(item_id)
            })
            .await?;
    }
    Ok(())
}

/// The file ending for a picture the reader can draw. `None` for anything else, and for the
/// dots a page counts its readers with.
fn picture_ending(bytes: &[u8]) -> Option<&'static str> {
    let ending = match image::guess_format(bytes).ok()? {
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::Gif => "gif",
        image::ImageFormat::WebP => "webp",
        _ => return None,
    };
    let picture = inkling_media::decode_image_checked(bytes).ok()?;
    (picture.width() > 2 && picture.height() > 2).then_some(ending)
}

/// The colors shown beside a picture.
const PALETTE_SWATCHES: usize = 5;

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
        let (palette, coverages) = inkling_media::analyze_colors(&decoded, PALETTE_SWATCHES);
        Ok::<_, inkling_media::MediaError>((thumb, palette, coverages))
    })
    .await?;
    let (thumb, palette, coverages) = match drawn {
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
            metadata_patch: Some(Map::from_iter([("palette".to_owned(), palette.into())])),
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

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_protocol::rpc::CaptureUrlInput;

    #[derive(Debug)]
    struct NoWords;

    impl OcrEngine for NoWords {
        fn recognize(&self, _: &[u8]) -> Result<String, OcrError> {
            Ok(String::new())
        }
    }

    #[tokio::test]
    async fn a_read_post_is_found_by_its_words_and_keeps_a_given_title() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = Arc::new(LibraryPaths::new(dir.path()));
        paths.ensure_dirs().expect("dirs");
        let db = Arc::new(LibraryDb::open(paths.database()).await.expect("database"));
        let ctx = JobContext {
            db: Arc::clone(&db),
            paths,
            embedder: Arc::new(inkling_ai::HashingEmbedder::default()),
            ocr: Arc::new(NoWords),
            fetch_options: FetchOptions::default(),
        };
        let link = "https://x.com/i/status/301";
        let saved = db
            .capture_url(CaptureUrlInput {
                source_url: link.to_owned(),
                capture_source: None,
                title: Some("Read this later".to_owned()),
            })
            .await
            .expect("capture");
        let item = load_item(&db, &saved.detail.id).await.expect("item");
        let post = inkling_ingest::parse_x_post(link).expect("post");
        let read = inkling_ingest::XPost {
            author_name: Some("Mara Okafor".to_owned()),
            author_handle: Some("mara_okafor".to_owned()),
            text: "Tide tables, annotated".to_owned(),
            ..Default::default()
        };

        let page = inkling_ingest::XPostPage {
            quote: Some(inkling_ingest::XQuote {
                verified: None,
                author_name: Some("Tomas Rey".to_owned()),
                author_handle: Some("tomas_rey".to_owned()),
                text: "Herons at the weir".to_owned(),
                pictures: Vec::new(),
            }),
            poll: vec![inkling_ingest::XPollChoice {
                label: "Neap".to_owned(),
                votes: 3,
            }],
            ..Default::default()
        };

        keep_post_words(&ctx, &item, &post, read, &page)
            .await
            .expect("kept");

        let item = load_item(&db, &saved.detail.id).await.expect("item");
        assert_eq!(item.detail.title.as_deref(), Some("Read this later"));
        assert_eq!(
            item.detail.metadata["social"]["authorHandle"],
            "mara_okafor"
        );
        assert_eq!(item.detail.metadata["social"]["poll"][0]["votes"], 3);
        for words in ["tide", "okafor", "herons", "neap"] {
            let found = db.search_text(words, 10, false).await.expect("search");
            assert_eq!(found.len(), 1, "{words}");
        }
    }

    #[tokio::test]
    async fn a_posts_pictures_and_its_quotes_are_copied_into_the_library() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = Arc::new(LibraryPaths::new(dir.path()));
        paths.ensure_dirs().expect("dirs");
        let db = Arc::new(LibraryDb::open(paths.database()).await.expect("database"));
        let ctx = JobContext {
            db: Arc::clone(&db),
            paths: Arc::clone(&paths),
            embedder: Arc::new(inkling_ai::HashingEmbedder::default()),
            ocr: Arc::new(NoWords),
            fetch_options: FetchOptions {
                allow_private_ips: true,
                ..FetchOptions::default()
            },
        };
        let server = serve_picture().await;
        let link = "https://x.com/i/status/302";
        let saved = db
            .capture_url(CaptureUrlInput {
                source_url: link.to_owned(),
                capture_source: None,
                title: None,
            })
            .await
            .expect("capture");
        let item = load_item(&db, &saved.detail.id).await.expect("item");
        let post = inkling_ingest::parse_x_post(link).expect("post");
        let picture = |kind, path: &str| inkling_ingest::XPicture {
            kind,
            url: format!("{server}/{path}"),
        };
        let page = inkling_ingest::XPostPage {
            pictures: vec![
                picture(inkling_ingest::XPictureKind::Photo, "a.png"),
                picture(inkling_ingest::XPictureKind::Video, "missing.png"),
                picture(inkling_ingest::XPictureKind::Gif, "c.png"),
            ],
            quote: Some(inkling_ingest::XQuote {
                verified: None,
                author_name: None,
                author_handle: None,
                text: "Weir".to_owned(),
                pictures: vec![picture(inkling_ingest::XPictureKind::Photo, "d.png")],
            }),
            ..Default::default()
        };
        let read = inkling_ingest::XPost::default;

        let social = keep_post_words(&ctx, &item, &post, read(), &page)
            .await
            .expect("words");
        keep_post_pictures(&ctx, &item, social, &page)
            .await
            .expect("pictures");

        let item = load_item(&db, &saved.detail.id).await.expect("item");
        let id = &item.detail.id;
        let social = &item.detail.metadata["social"];
        assert_eq!(
            social["media"],
            serde_json::json!([
                { "kind": "photo", "path": format!("assets/items/{id}/x-media-0.png") },
                { "kind": "gif", "path": format!("assets/items/{id}/x-media-2.png") },
            ])
        );
        let quoted = format!("assets/items/{id}/x-quote-media-0.png");
        assert_eq!(social["quote"]["media"][0]["path"], quoted.as_str());
        assert!(paths.root().join(&quoted).is_file());
        assert!(item.detail.thumbnail_path.is_some());

        // X does not always serve the page again: what was kept stays.
        keep_post_words(
            &ctx,
            &item,
            &post,
            read(),
            &inkling_ingest::XPostPage::default(),
        )
        .await
        .expect("read again");
        let again = load_item(&db, id).await.expect("item");
        assert_eq!(again.detail.metadata["social"]["media"], social["media"]);
        assert_eq!(again.detail.metadata["social"]["quote"], social["quote"]);
    }

    #[tokio::test]
    async fn an_articles_pictures_are_copied_for_the_reader() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = Arc::new(LibraryPaths::new(dir.path()));
        paths.ensure_dirs().expect("dirs");
        let db = Arc::new(LibraryDb::open(paths.database()).await.expect("database"));
        let ctx = JobContext {
            db: Arc::clone(&db),
            paths: Arc::clone(&paths),
            embedder: Arc::new(inkling_ai::HashingEmbedder::default()),
            ocr: Arc::new(NoWords),
            fetch_options: FetchOptions {
                allow_private_ips: true,
                ..FetchOptions::default()
            },
        };
        let server = serve_picture().await;
        let saved = db
            .capture_url(CaptureUrlInput {
                source_url: "https://example.com/tides".to_owned(),
                capture_source: None,
                title: None,
            })
            .await
            .expect("capture");
        let id = saved.detail.id;
        let mut metadata = Map::new();
        let html =
            format!(r#"<p>Weir</p><img src="{server}/a.png"><img src="{server}/missing.png">"#);
        metadata.insert("articleHtml".to_owned(), html.into());
        db.update_item(UpdateItemInput {
            metadata_patch: Some(metadata),
            ..no_changes(&id)
        })
        .await
        .expect("page");

        handle_article_images(&ctx, &id).await.expect("kept");

        let item = load_item(&db, &id).await.expect("item");
        let path = format!("assets/items/{id}/article-0.png");
        assert_eq!(
            item.detail.metadata["localImages"],
            serde_json::json!({ format!("{server}/a.png"): path })
        );
        assert!(paths.root().join(&path).is_file());
    }

    /// Answers every request with a small picture, but for `missing.png`.
    async fn serve_picture() -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(8, 6)
            .write_to(&mut png, image::ImageFormat::Png)
            .expect("png");
        let png = png.into_inner();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listen");
        let address = listener.local_addr().expect("address");
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = [0; 2048];
                let read = stream.read(&mut request).await.unwrap_or(0);
                let missing = String::from_utf8_lossy(&request[..read]).contains("/missing.png");
                let (status, body): (_, &[u8]) = if missing {
                    ("404 Not Found", &[])
                } else {
                    ("200 OK", &png)
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: image/png\r\ncontent-length: {}\r\n\
                     connection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(body).await;
            }
        });
        format!("http://{address}")
    }

    #[tokio::test]
    async fn a_pictures_colors_are_kept_for_search_and_the_panel_beside_it() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = Arc::new(LibraryPaths::new(dir.path()));
        paths.ensure_dirs().expect("dirs");
        let db = Arc::new(LibraryDb::open(paths.database()).await.expect("database"));
        let ctx = JobContext {
            db: Arc::clone(&db),
            paths: Arc::clone(&paths),
            embedder: Arc::new(inkling_ai::HashingEmbedder::default()),
            ocr: Arc::new(NoWords),
            fetch_options: FetchOptions::default(),
        };
        let mut picture = image::RgbImage::from_pixel(8, 8, image::Rgb([20, 60, 220]));
        picture.put_pixel(0, 0, image::Rgb([240, 240, 240]));
        let mut bytes = std::io::Cursor::new(Vec::new());
        picture
            .write_to(&mut bytes, image::ImageFormat::Png)
            .expect("png");
        let saved = db
            .create_file_item(inkling_db::repo::items::NewFileItem {
                id: "blue".to_owned(),
                kind: ItemKind::Image,
                title: "Blue".to_owned(),
                source_label: None,
                local_asset_path: "assets/items/blue/blue.png".to_owned(),
                metadata: Map::new(),
            })
            .await
            .expect("saved");
        files::write_asset(&paths, "blue", "blue.png", bytes.get_ref())
            .await
            .expect("file");

        handle_process_image(&ctx, &saved.detail.id)
            .await
            .expect("processed");

        let item = load_item(&db, "blue").await.expect("item");
        assert_eq!(
            item.detail.palette.as_deref(),
            Some(["#1030d0".to_owned(), "#f0f0f0".to_owned()].as_slice())
        );
        let shown = db.cards_showing_colors(&["blue"], 10).await.expect("blue");
        assert_eq!(shown.len(), 1);
    }

    #[tokio::test]
    async fn a_saved_link_gets_the_card_for_what_it_is() {
        let dir = tempfile::tempdir().expect("tempdir");
        let paths = Arc::new(LibraryPaths::new(dir.path()));
        paths.ensure_dirs().expect("dirs");
        let db = Arc::new(LibraryDb::open(paths.database()).await.expect("database"));
        let ctx = JobContext {
            db: Arc::clone(&db),
            paths,
            embedder: Arc::new(inkling_ai::HashingEmbedder::default()),
            ocr: Arc::new(NoWords),
            fetch_options: FetchOptions::default(),
        };
        // Each link is shortened, so only the page it lands on says what it is. No page
        // here offers a picture, so nothing is fetched.
        let plain = "<title>A page</title>";
        let described = r#"<title>Tide Tables</title><script type="application/ld+json">
            {"@type":"Book","name":"Tide Tables","author":{"name":"Mara Okafor"}}</script>"#;
        for (number, lands, html, kind) in [
            (1, "https://www.youtube.com/watch?v=abc", plain, "Video"),
            (2, "https://mastodon.social/@rust/1122334455", plain, "Post"),
            (
                3,
                "https://www.goodreads.com/book/show/12345",
                plain,
                "Book",
            ),
            (4, "https://example.com/essay", plain, "Article"),
            (5, "https://press.example/titles/tides", described, "Book"),
        ] {
            let saved = db
                .capture_url(CaptureUrlInput {
                    source_url: format!("https://sho.rt/{number}"),
                    capture_source: None,
                    title: None,
                })
                .await
                .expect("capture");
            let item = load_item(&db, &saved.detail.id).await.expect("item");
            let page = FetchedDocument {
                final_url: lands.to_owned(),
                status: 200,
                content_type: Some("text/html".to_owned()),
                bytes: html.as_bytes().to_vec(),
            };
            read_page(&ctx, &item, &page).await.expect("read");
            let item = load_item(&db, &saved.detail.id).await.expect("item");
            assert_eq!(item.detail.kind, kind, "{lands}");
            if number == 5 {
                assert_eq!(item.detail.metadata["author"], "Mara Okafor");
            }
        }
    }
}
