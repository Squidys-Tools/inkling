use crate::DbError;
use crate::entities::item;
use inkling_protocol::{CardMetadata, ItemDetail, ItemRecord, LibraryCard};
use serde_json::{Map, Value};

pub(crate) fn parse_metadata(raw: &str) -> Map<String, Value> {
    serde_json::from_str::<Map<String, Value>>(raw).unwrap_or_default()
}

pub(crate) fn extract_palette(meta: &Map<String, Value>) -> Option<Vec<String>> {
    let arr = meta.get("palette")?.as_array()?;
    let colors: Vec<String> = arr
        .iter()
        .filter_map(|v| v.as_str().map(ToOwned::to_owned))
        .collect();
    if colors.is_empty() {
        None
    } else {
        Some(colors)
    }
}

pub(crate) fn has_article_content(meta: &Map<String, Value>) -> bool {
    meta.get("articleHtml")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty())
}

pub(crate) fn card_metadata(meta: &Map<String, Value>) -> CardMetadata {
    CardMetadata {
        social: meta.get("social").cloned(),
        image_urls: meta.get("imageUrls").cloned(),
        image_dimensions: meta.get("imageDimensions").cloned(),
        lead_image_path: meta.get("leadImagePath").cloned(),
        media_width: meta.get("mediaWidth").cloned(),
        media_height: meta.get("mediaHeight").cloned(),
        media_aspect_ratio: meta.get("mediaAspectRatio").cloned(),
        pdf_page_count: meta.get("pdfPageCount").cloned(),
        duration_seconds: meta.get("durationSeconds").cloned(),
        file_size_bytes: meta.get("fileSizeBytes").cloned(),
        reading_minutes: meta.get("readingMinutes").cloned(),
        author: meta.get("author").cloned(),
        book: meta.get("book").cloned(),
    }
}

pub(crate) fn model_to_card(model: &item::Model) -> LibraryCard {
    let meta = parse_metadata(&model.metadata);
    LibraryCard {
        id: model.id.clone(),
        kind: model.kind.clone(),
        title: model.title.clone(),
        description: model.description.clone(),
        source_url: model.source_url.clone(),
        source_label: model.source_label.clone(),
        local_asset_path: model.local_asset_path.clone(),
        thumbnail_path: model.thumbnail_path.clone(),
        palette: extract_palette(&meta),
        ocr_text: model.ocr_text.clone(),
        created_at: model.created_at,
        archived: model.archived != 0,
        has_article_content: has_article_content(&meta),
        metadata: card_metadata(&meta),
        updated_at: model.updated_at,
    }
}

pub(crate) fn model_to_detail(model: item::Model) -> ItemDetail {
    let mut meta = parse_metadata(&model.metadata);
    let palette = extract_palette(&meta);
    meta.remove("articleHtml");
    ItemDetail {
        id: model.id,
        kind: model.kind,
        title: model.title,
        description: model.description,
        source_url: model.source_url,
        source_label: model.source_label,
        local_asset_path: model.local_asset_path,
        thumbnail_path: model.thumbnail_path,
        palette,
        ocr_text: model.ocr_text,
        created_at: model.created_at,
        archived: model.archived != 0,
        body: model.body,
        body_format: model.body_format,
        note: model.note,
        metadata: meta,
        updated_at: model.updated_at,
    }
}

pub(crate) fn model_to_record(model: item::Model) -> ItemRecord {
    let meta = parse_metadata(&model.metadata);
    let has_article = has_article_content(&meta);
    ItemRecord {
        detail: model_to_detail(model),
        has_article_content: has_article,
    }
}

pub(crate) fn encode_cursor(updated_at: i64, id: &str) -> String {
    format!("{updated_at}:{id}")
}

pub(crate) fn decode_cursor(cursor: &str) -> Result<(i64, String), DbError> {
    let Some((ts, id)) = cursor.split_once(':') else {
        return Err(DbError::InvalidArgument(format!(
            "invalid cursor `{cursor}`"
        )));
    };
    let updated_at = ts
        .parse::<i64>()
        .map_err(|_| DbError::InvalidArgument(format!("invalid cursor timestamp `{cursor}`")))?;
    if id.is_empty() {
        return Err(DbError::InvalidArgument(format!(
            "empty cursor id `{cursor}`"
        )));
    }
    Ok((updated_at, id.to_owned()))
}
