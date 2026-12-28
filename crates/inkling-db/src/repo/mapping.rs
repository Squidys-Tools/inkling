use crate::DbError;
use crate::entities::item;
use inkling_protocol::{CardMetadata, ItemDetail, ItemRecord, LibraryCard};
use serde_json::{Map, Value};

pub(crate) fn parse_metadata(raw: &str) -> Map<String, Value> {
    if raw.is_empty() || raw == "{}" {
        return Map::new();
    }
    serde_json::from_str::<Map<String, Value>>(raw).unwrap_or_default()
}

pub(crate) fn extract_palette(meta: &Map<String, Value>) -> Option<Vec<String>> {
    let arr = meta.get("palette")?.as_array()?;
    let mut colors = Vec::with_capacity(arr.len());
    for value in arr {
        if let Some(color) = value.as_str() {
            colors.push(color.to_owned());
        }
    }
    if colors.is_empty() {
        None
    } else {
        Some(colors)
    }
}

fn take_palette(meta: &mut Map<String, Value>) -> Option<Vec<String>> {
    let Value::Array(arr) = meta.remove("palette")? else {
        return None;
    };
    let mut colors = Vec::with_capacity(arr.len());
    for value in arr {
        if let Value::String(color) = value {
            colors.push(color);
        }
    }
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

fn take_card_metadata(meta: &mut Map<String, Value>) -> CardMetadata {
    CardMetadata {
        social: meta.remove("social"),
        image_urls: meta.remove("imageUrls"),
        image_dimensions: meta.remove("imageDimensions"),
        lead_image_path: meta.remove("leadImagePath"),
        media_width: meta.remove("mediaWidth"),
        media_height: meta.remove("mediaHeight"),
        media_aspect_ratio: meta.remove("mediaAspectRatio"),
        pdf_page_count: meta.remove("pdfPageCount"),
        duration_seconds: meta.remove("durationSeconds"),
        file_size_bytes: meta.remove("fileSizeBytes"),
        reading_minutes: meta.remove("readingMinutes"),
        author: meta.remove("author"),
        book: meta.remove("book"),
    }
}

pub(crate) fn model_to_card(model: item::Model) -> LibraryCard {
    let mut meta = parse_metadata(&model.metadata);
    let has_article = has_article_content(&meta);
    let palette = take_palette(&mut meta);
    let metadata = take_card_metadata(&mut meta);
    LibraryCard {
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
        has_article_content: has_article,
        metadata,
        updated_at: model.updated_at,
    }
}

fn model_into_detail_and_flag(model: item::Model) -> (ItemDetail, bool) {
    let mut meta = parse_metadata(&model.metadata);
    let has_article = has_article_content(&meta);
    let palette = extract_palette(&meta);
    meta.remove("articleHtml");
    let detail = ItemDetail {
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
    };
    (detail, has_article)
}

pub(crate) fn model_to_detail(model: item::Model) -> ItemDetail {
    model_into_detail_and_flag(model).0
}

pub(crate) fn model_to_record(model: item::Model) -> ItemRecord {
    let (detail, has_article_content) = model_into_detail_and_flag(model);
    ItemRecord {
        detail,
        has_article_content,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_model(metadata: &str) -> item::Model {
        item::Model {
            id: "item-1".to_owned(),
            kind: "Article".to_owned(),
            title: Some("Title".to_owned()),
            description: Some("Desc".to_owned()),
            body: "Body".to_owned(),
            body_format: "md".to_owned(),
            note: "Note".to_owned(),
            source_url: Some("https://example.com".to_owned()),
            source_label: Some("example.com".to_owned()),
            local_asset_path: None,
            thumbnail_path: None,
            ocr_text: String::new(),
            metadata: metadata.to_owned(),
            created_at: 100,
            updated_at: 200,
            archived: 0,
            favorite: 0,
        }
    }

    #[test]
    fn model_to_card_and_record_extract_metadata_and_strip_article_html_in_single_pass() {
        let meta = r##"{"palette":["#112233","#445566"],"author":"Ada","articleHtml":"<p>hi</p>","extra":true}"##;
        let card = model_to_card(sample_model(meta));
        assert_eq!(
            card.palette,
            Some(vec!["#112233".to_owned(), "#445566".to_owned()])
        );
        assert!(card.has_article_content);
        assert_eq!(card.metadata.author, Some(Value::String("Ada".to_owned())));

        let record = model_to_record(sample_model(meta));
        assert!(record.has_article_content);
        assert!(!record.detail.metadata.contains_key("articleHtml"));
        assert_eq!(
            record.detail.metadata.get("extra"),
            Some(&Value::Bool(true))
        );
        assert_eq!(
            record.detail.palette,
            Some(vec!["#112233".to_owned(), "#445566".to_owned()])
        );

        let empty_card = model_to_card(sample_model("{}"));
        assert_eq!(empty_card.palette, None);
        assert!(!empty_card.has_article_content);
    }
}
