use inkling_ai::Embedder;
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_fetch::{FetchOptions, fetch_url};
use inkling_ocr::{NoopOcrEngine, OcrEngine};
use inkling_protocol::rpc::UpdateItemInput;
use inkling_protocol::{Job, SimilarityBy};
use std::sync::Arc;
use thiserror::Error;

const DEFAULT_MAX_ATTEMPTS: u32 = 3;

#[derive(Debug, Error)]
pub enum JobExecError {
    #[error("database error: {0}")]
    Db(#[from] inkling_db::DbError),
    #[error("fetch error: {0}")]
    Fetch(#[from] inkling_fetch::FetchError),
    #[error("image decode error: {0}")]
    Image(#[from] image::ImageError),
    #[error("media error: {0}")]
    Media(#[from] inkling_media::MediaError),
    #[error("pdf error: {0}")]
    Pdf(#[from] inkling_pdf::PdfError),
    #[error("epub error: {0}")]
    Epub(#[from] inkling_epub::EpubError),
    #[error("ocr error: {0}")]
    Ocr(#[from] inkling_ocr::OcrError),
    #[error("ai error: {0}")]
    Ai(#[from] inkling_ai::AiError),
    #[error("asset path error: {0}")]
    Path(#[from] inkling_core::PathError),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("item `{0}` not found")]
    ItemNotFound(String),
}

/// Shared execution context passed to every background job handler.
pub struct JobContext {
    pub db: Arc<LibraryDb>,
    pub paths: Arc<LibraryPaths>,
    pub embedder: Arc<dyn Embedder>,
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
        "extract-url" => handle_extract_url(ctx, &job.item_id).await,
        "process-image" => handle_process_image(ctx, &job.item_id).await,
        "extract-pdf" => handle_extract_pdf(ctx, &job.item_id).await,
        "extract-epub" => handle_extract_epub(ctx, &job.item_id).await,
        "ocr-image" => handle_ocr_image(ctx, &job.item_id).await,
        "embed-item" => handle_embed_item(ctx, &job.item_id).await,
        other => {
            tracing::debug!(job_id = %job.id, kind = other, "ignoring unknown job kind");
            Ok(())
        }
    }
}

fn title_is_empty(title: Option<&str>) -> bool {
    title.is_none_or(|t| t.trim().is_empty())
}

async fn handle_extract_url(ctx: &JobContext, item_id: &str) -> Result<(), JobExecError> {
    let item = ctx
        .db
        .get_item(item_id)
        .await?
        .ok_or_else(|| JobExecError::ItemNotFound(item_id.to_owned()))?;
    let Some(url) = item.detail.source_url.as_deref() else {
        return Ok(());
    };
    let doc = fetch_url(url, &ctx.fetch_options).await?;
    let html = doc.text_lossy();
    let parsed_url = url::Url::parse(&doc.final_url).ok();
    let extracted = inkling_ingest::extract_document(&html, parsed_url.as_ref());

    // Quiet intelligence: preserve any title the user explicitly supplied.
    let title = if title_is_empty(item.detail.title.as_deref()) {
        extracted.title
    } else {
        None
    };

    let _ = ctx
        .db
        .update_item(UpdateItemInput {
            id: item_id.to_owned(),
            title,
            description: extracted.description,
            body: (!extracted.plain_text.is_empty()).then_some(extracted.plain_text),
            body_format: None,
            note: None,
            source_url: Some(doc.final_url),
            source_label: None,
            local_asset_path: None,
            thumbnail_path: None,
            metadata: None,
            metadata_patch: None,
        })
        .await?;
    let _ = ctx
        .db
        .enqueue_job(item_id, "embed-item", DEFAULT_MAX_ATTEMPTS)
        .await?;
    Ok(())
}

async fn handle_process_image(ctx: &JobContext, item_id: &str) -> Result<(), JobExecError> {
    let item = ctx
        .db
        .get_item(item_id)
        .await?
        .ok_or_else(|| JobExecError::ItemNotFound(item_id.to_owned()))?;
    let Some(rel) = item.detail.local_asset_path.as_deref() else {
        return Ok(());
    };
    let asset_path = ctx.paths.resolve_existing_asset(rel)?;
    let bytes = tokio::fs::read(&asset_path).await?;
    let thumb =
        inkling_media::generate_thumbnail(&bytes, inkling_media::DEFAULT_THUMBNAIL_MAX_EDGE)?;
    let thumb_dir = ctx.paths.item_assets_dir(item_id)?;
    tokio::fs::create_dir_all(&thumb_dir).await?;
    let thumb_rel = format!("assets/items/{item_id}/thumb.png");
    tokio::fs::write(thumb_dir.join("thumb.png"), &thumb.bytes).await?;

    let decoded = image::load_from_memory(&bytes)?;
    let (_swatches, coverages) = inkling_media::analyze_colors(&decoded, 4);
    for cov in coverages {
        ctx.db
            .upsert_item_color(item_id, cov.family, cov.coverage)
            .await?;
    }

    let _ = ctx
        .db
        .update_item(UpdateItemInput {
            id: item_id.to_owned(),
            title: None,
            description: None,
            body: None,
            body_format: None,
            note: None,
            source_url: None,
            source_label: None,
            local_asset_path: None,
            thumbnail_path: Some(thumb_rel),
            metadata: None,
            metadata_patch: None,
        })
        .await?;
    Ok(())
}

async fn handle_extract_pdf(ctx: &JobContext, item_id: &str) -> Result<(), JobExecError> {
    let item = ctx
        .db
        .get_item(item_id)
        .await?
        .ok_or_else(|| JobExecError::ItemNotFound(item_id.to_owned()))?;
    let Some(rel) = item.detail.local_asset_path.as_deref() else {
        return Ok(());
    };
    let asset_path = ctx.paths.resolve_existing_asset(rel)?;
    let bytes = tokio::fs::read(&asset_path).await?;
    let extracted = tokio::task::spawn_blocking(move || inkling_pdf::extract_pdf(&bytes))
        .await
        .map_err(|err| std::io::Error::other(err.to_string()))??;
    if !extracted.text.is_empty() {
        let title = if title_is_empty(item.detail.title.as_deref()) {
            extracted.metadata.title
        } else {
            None
        };
        let _ = ctx
            .db
            .update_item(UpdateItemInput {
                id: item_id.to_owned(),
                title,
                description: None,
                body: Some(extracted.text),
                body_format: None,
                note: None,
                source_url: None,
                source_label: None,
                local_asset_path: None,
                thumbnail_path: None,
                metadata: None,
                metadata_patch: None,
            })
            .await?;
        let _ = ctx
            .db
            .enqueue_job(item_id, "embed-item", DEFAULT_MAX_ATTEMPTS)
            .await?;
    }
    Ok(())
}

async fn handle_extract_epub(ctx: &JobContext, item_id: &str) -> Result<(), JobExecError> {
    let item = ctx
        .db
        .get_item(item_id)
        .await?
        .ok_or_else(|| JobExecError::ItemNotFound(item_id.to_owned()))?;
    let Some(rel) = item.detail.local_asset_path.as_deref() else {
        return Ok(());
    };
    let asset_path = ctx.paths.resolve_existing_asset(rel)?;
    let bytes = tokio::fs::read(&asset_path).await?;
    let extracted = tokio::task::spawn_blocking(move || inkling_epub::extract_epub(&bytes))
        .await
        .map_err(|err| std::io::Error::other(err.to_string()))??;
    if !extracted.text.is_empty() {
        let title = if title_is_empty(item.detail.title.as_deref()) {
            extracted.metadata.title
        } else {
            None
        };
        let _ = ctx
            .db
            .update_item(UpdateItemInput {
                id: item_id.to_owned(),
                title,
                description: extracted.metadata.description,
                body: Some(extracted.text),
                body_format: None,
                note: None,
                source_url: None,
                source_label: None,
                local_asset_path: None,
                thumbnail_path: None,
                metadata: None,
                metadata_patch: None,
            })
            .await?;
        let _ = ctx
            .db
            .enqueue_job(item_id, "embed-item", DEFAULT_MAX_ATTEMPTS)
            .await?;
    }
    Ok(())
}

async fn handle_ocr_image(ctx: &JobContext, item_id: &str) -> Result<(), JobExecError> {
    let item = ctx
        .db
        .get_item(item_id)
        .await?
        .ok_or_else(|| JobExecError::ItemNotFound(item_id.to_owned()))?;
    let Some(rel) = item.detail.local_asset_path.as_deref() else {
        return Ok(());
    };
    let asset_path = ctx.paths.resolve_existing_asset(rel)?;
    let bytes = tokio::fs::read(&asset_path).await?;
    let engine = NoopOcrEngine;
    let text = engine.recognize(&bytes).await?;
    if !text.is_empty() {
        let _ = ctx
            .db
            .update_item(UpdateItemInput {
                id: item_id.to_owned(),
                title: None,
                description: None,
                body: Some(text),
                body_format: None,
                note: None,
                source_url: None,
                source_label: None,
                local_asset_path: None,
                thumbnail_path: None,
                metadata: None,
                metadata_patch: None,
            })
            .await?;
    }
    Ok(())
}

async fn handle_embed_item(ctx: &JobContext, item_id: &str) -> Result<(), JobExecError> {
    let item = ctx
        .db
        .get_item(item_id)
        .await?
        .ok_or_else(|| JobExecError::ItemNotFound(item_id.to_owned()))?;
    let combined = format!(
        "{}\n{}\n{}",
        item.detail.title.as_deref().unwrap_or_default(),
        item.detail.description.as_deref().unwrap_or_default(),
        item.detail.body
    );
    let trimmed = combined.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let embedder = Arc::clone(&ctx.embedder);
    let owned = trimmed.to_owned();
    let vector = tokio::task::spawn_blocking(move || embedder.embed(&owned))
        .await
        .map_err(|err| std::io::Error::other(err.to_string()))??;
    ctx.db
        .upsert_embedding(item_id, SimilarityBy::Text, "inkling-v1", &vector)
        .await?;
    Ok(())
}
