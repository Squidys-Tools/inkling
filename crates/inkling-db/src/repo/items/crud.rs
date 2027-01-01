use crate::entities::{item, space_exclusion, space_item};
use crate::repo::mapping::{
    MAX_BODY_BYTES, MAX_DESCRIPTION_BYTES, MAX_NOTE_BYTES, MAX_TITLE_BYTES, MAX_URL_BYTES,
    model_to_card, model_to_detail, model_to_record, parse_metadata, serialize_bounded_metadata,
    validate_field_len,
};
use crate::{DbError, LibraryDb};
use inkling_core::{LibraryPaths, display_source_label, new_id, now_millis};
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput, UpdateItemInput};
use inkling_protocol::{CapturedItem, ItemContent, ItemKind, ItemRecord, LibraryCard, job_kind};
use sea_orm::sea_query::Expr;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DbBackend, EntityTrait, QueryFilter,
    QuerySelect, Set, Statement,
};
use serde_json::{Map, Value};
use std::collections::HashSet;

const DEFAULT_JOB_ATTEMPTS: u32 = 3;

/// An item to be made for a saved file.
#[derive(Debug, Clone)]
pub struct NewFileItem {
    pub id: String,
    pub kind: ItemKind,
    pub title: String,
    pub source_label: Option<String>,
    /// Relative to the library, under `assets/`.
    pub local_asset_path: String,
    pub metadata: Map<String, Value>,
}

/// A note with neither body nor note text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlankNote {
    pub id: String,
    pub local_asset_path: Option<String>,
}

impl LibraryDb {
    /// Creates a new Note item via `SeaORM` `ActiveModel`.
    pub async fn create_note(&self, input: CreateNoteInput) -> Result<CapturedItem, DbError> {
        self.create_note_with_id(new_id(), input).await
    }

    /// Creates a new Note item using a caller-supplied unique `id` (for optimistic UI write-through).
    pub async fn create_note_with_id(
        &self,
        id: String,
        input: CreateNoteInput,
    ) -> Result<CapturedItem, DbError> {
        if let Some(ref title) = input.title {
            validate_field_len("title", title, MAX_TITLE_BYTES)?;
        }
        validate_field_len("body", &input.body, MAX_BODY_BYTES)?;
        let now = now_millis();
        let mut meta = input.metadata.unwrap_or_default();
        if input.sample == Some(true) {
            meta.insert("sample".to_owned(), Value::Bool(true));
        }
        let metadata_json = serialize_bounded_metadata(&meta)?;
        let inserted = item::ActiveModel {
            id: Set(id),
            kind: Set(ItemKind::Note.as_str().to_owned()),
            title: Set(input.title.filter(|t| !t.trim().is_empty())),
            description: Set(None),
            body: Set(input.body),
            body_format: Set("md".to_owned()),
            note: Set(String::new()),
            source_url: Set(None),
            source_label: Set(None),
            local_asset_path: Set(None),
            thumbnail_path: Set(None),
            ocr_text: Set(String::new()),
            metadata: Set(metadata_json),
            created_at: Set(now),
            updated_at: Set(now),
            archived: Set(0),
            favorite: Set(0),
        }
        .insert(self.conn())
        .await?;

        Ok(CapturedItem {
            detail: model_to_detail(inserted),
            existing: false,
        })
    }

    /// Creates a new Quote item via `SeaORM`.
    pub async fn create_quote(&self, input: CreateQuoteInput) -> Result<CapturedItem, DbError> {
        self.create_quote_with_id(new_id(), input).await
    }

    /// Creates a new Quote item using a caller-supplied unique `id`.
    pub async fn create_quote_with_id(
        &self,
        id: String,
        input: CreateQuoteInput,
    ) -> Result<CapturedItem, DbError> {
        validate_field_len("body", &input.body, MAX_BODY_BYTES)?;
        if let Some(ref attr) = input.attribution {
            validate_field_len("attribution", attr, MAX_TITLE_BYTES)?;
        }
        if let Some(ref url) = input.source_url {
            validate_field_len("sourceUrl", url, MAX_URL_BYTES)?;
        }
        let now = now_millis();
        let mut meta = input.metadata.unwrap_or_default();
        if input.sample == Some(true) {
            meta.insert("sample".to_owned(), Value::Bool(true));
        }
        let metadata_json = serialize_bounded_metadata(&meta)?;
        let source_label = input
            .attribution
            .filter(|a| !a.trim().is_empty())
            .or_else(|| input.source_url.as_deref().and_then(display_source_label));
        let inserted = item::ActiveModel {
            id: Set(id),
            kind: Set(ItemKind::Quote.as_str().to_owned()),
            title: Set(None),
            description: Set(None),
            body: Set(input.body),
            body_format: Set("plain".to_owned()),
            note: Set(String::new()),
            source_url: Set(input.source_url),
            source_label: Set(source_label),
            local_asset_path: Set(None),
            thumbnail_path: Set(None),
            ocr_text: Set(String::new()),
            metadata: Set(metadata_json),
            created_at: Set(now),
            updated_at: Set(now),
            archived: Set(0),
            favorite: Set(0),
        }
        .insert(self.conn())
        .await?;

        Ok(CapturedItem {
            detail: model_to_detail(inserted),
            existing: false,
        })
    }

    /// Captures a URL instantaneously (rule 1: capture is instant), deduplicating by `source_url`.
    pub async fn capture_url(&self, input: CaptureUrlInput) -> Result<CapturedItem, DbError> {
        self.capture_url_with_id(new_id(), input).await
    }

    /// Captures a URL using a caller-supplied unique `id` when inserting a new row.
    pub async fn capture_url_with_id(
        &self,
        id: String,
        input: CaptureUrlInput,
    ) -> Result<CapturedItem, DbError> {
        let trimmed = input.source_url.trim().to_owned();
        if trimmed.is_empty() {
            return Err(DbError::InvalidArgument(
                "sourceUrl cannot be empty".to_owned(),
            ));
        }
        validate_field_len("sourceUrl", &trimmed, MAX_URL_BYTES)?;
        if let Some(ref title) = input.title {
            validate_field_len("title", title, MAX_TITLE_BYTES)?;
        }

        let cleaned_title = input
            .title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(ToOwned::to_owned);

        // Held until the row is in, so that two saves of one page make one item.
        let _intake = self.intake().await;
        if let Some(existing) = self.find_page(&trimmed).await? {
            let needs_restore = existing.archived != 0;
            let needs_title = existing.title.is_none() && cleaned_title.is_some();
            if needs_restore || needs_title {
                let original_created_at = existing.created_at;
                let mut active: item::ActiveModel = existing.into();
                if needs_restore {
                    active.archived = Set(0);
                }
                if needs_title {
                    active.title = Set(cleaned_title);
                }
                active.created_at = Set(original_created_at);
                active.updated_at = Set(now_millis());
                let updated = active.update(self.conn()).await?;
                return Ok(CapturedItem {
                    detail: model_to_detail(updated),
                    existing: true,
                });
            }
            return Ok(CapturedItem {
                detail: model_to_detail(existing),
                existing: true,
            });
        }

        let now = now_millis();
        let mut meta = Map::new();
        if let Some(src) = input.capture_source {
            meta.insert("captureSource".to_owned(), Value::String(src));
        }
        let source_label = display_source_label(&trimmed);
        let inserted = item::ActiveModel {
            id: Set(id),
            kind: Set(ItemKind::Article.as_str().to_owned()),
            title: Set(cleaned_title),
            description: Set(None),
            body: Set(String::new()),
            body_format: Set("md".to_owned()),
            note: Set(String::new()),
            source_url: Set(Some(trimmed)),
            source_label: Set(source_label),
            local_asset_path: Set(None),
            thumbnail_path: Set(None),
            ocr_text: Set(String::new()),
            metadata: Set(serialize_bounded_metadata(&meta)?),
            created_at: Set(now),
            updated_at: Set(now),
            archived: Set(0),
            favorite: Set(0),
        }
        .insert(self.conn())
        .await?;
        // Queued here so that no way of saving a link can forget to read the page.
        self.enqueue_job(&inserted.id, job_kind::EXTRACT_URL, DEFAULT_JOB_ATTEMPTS)
            .await?;

        Ok(CapturedItem {
            detail: model_to_detail(inserted),
            existing: false,
        })
    }

    /// Creates an item for a file already written under `assets/`, and queues the
    /// jobs that read it.
    pub async fn create_file_item(&self, input: NewFileItem) -> Result<CapturedItem, DbError> {
        validate_field_len("title", &input.title, MAX_TITLE_BYTES)?;
        let now = now_millis();
        let inserted = item::ActiveModel {
            id: Set(input.id),
            kind: Set(input.kind.as_str().to_owned()),
            title: Set(Some(input.title).filter(|t| !t.trim().is_empty())),
            description: Set(None),
            body: Set(String::new()),
            body_format: Set("md".to_owned()),
            note: Set(String::new()),
            source_url: Set(None),
            source_label: Set(input.source_label),
            local_asset_path: Set(Some(input.local_asset_path)),
            thumbnail_path: Set(None),
            ocr_text: Set(String::new()),
            metadata: Set(serialize_bounded_metadata(&input.metadata)?),
            created_at: Set(now),
            updated_at: Set(now),
            archived: Set(0),
            favorite: Set(0),
        }
        .insert(self.conn())
        .await?;
        self.enqueue_file_jobs(&inserted.id, input.kind).await?;

        Ok(CapturedItem {
            detail: model_to_detail(inserted),
            existing: false,
        })
    }

    /// Gives a saved link the kind its address shows, such as a video or a book. An item
    /// that keeps a file, or already has another kind, is left as it is.
    pub async fn set_link_kind(&self, id: &str, kind: ItemKind) -> Result<(), DbError> {
        item::Entity::update_many()
            .col_expr(item::Column::Kind, Expr::value(kind.as_str()))
            .filter(item::Column::Id.eq(id))
            .filter(item::Column::Kind.eq(ItemKind::Article.as_str()))
            .filter(item::Column::LocalAssetPath.is_null())
            .exec(self.conn())
            .await?;
        Ok(())
    }

    /// Makes an existing item the file at `local_asset_path`, merging `metadata`
    /// into its own, and queues the jobs that read it. Title and note are kept.
    pub async fn set_item_file(
        &self,
        id: &str,
        kind: ItemKind,
        local_asset_path: &str,
        metadata: Map<String, Value>,
    ) -> Result<(), DbError> {
        let existing = item::Entity::find_by_id(id.to_owned())
            .one(self.conn())
            .await?
            .ok_or_else(|| DbError::NotFound(id.to_owned()))?;
        let mut merged = parse_metadata(&existing.metadata);
        merged.extend(metadata);
        let mut active: item::ActiveModel = existing.into();
        active.kind = Set(kind.as_str().to_owned());
        active.local_asset_path = Set(Some(local_asset_path.to_owned()));
        active.metadata = Set(serialize_bounded_metadata(&merged)?);
        active.updated_at = Set(now_millis());
        active.update(self.conn()).await?;
        self.enqueue_file_jobs(id, kind).await
    }

    async fn enqueue_file_jobs(&self, id: &str, kind: ItemKind) -> Result<(), DbError> {
        let jobs: &[&str] = match kind {
            ItemKind::Image => &[job_kind::PROCESS_IMAGE, job_kind::OCR_IMAGE],
            ItemKind::Pdf => &[job_kind::EXTRACT_PDF],
            ItemKind::Book => &[job_kind::EXTRACT_EPUB],
            _ => &[],
        };
        for job in jobs {
            self.enqueue_job(id, job, DEFAULT_JOB_ATTEMPTS).await?;
        }
        Ok(())
    }

    /// Stores the text read from an item's own file.
    pub async fn set_ocr_text(&self, id: &str, text: String) -> Result<(), DbError> {
        validate_field_len("ocrText", &text, MAX_BODY_BYTES)?;
        let existing = item::Entity::find_by_id(id.to_owned())
            .one(self.conn())
            .await?
            .ok_or_else(|| DbError::NotFound(id.to_owned()))?;
        if existing.ocr_text == text {
            return Ok(());
        }
        let mut active: item::ActiveModel = existing.into();
        active.ocr_text = Set(text);
        active.updated_at = Set(now_millis());
        active.update(self.conn()).await?;
        Ok(())
    }

    /// Notes with no words at all: what an added file was once saved as.
    pub async fn blank_notes(&self) -> Result<Vec<BlankNote>, DbError> {
        Ok(item::Entity::find()
            .select_only()
            .columns([item::Column::Id, item::Column::LocalAssetPath])
            .filter(item::Column::Kind.eq(ItemKind::Note.as_str()))
            .filter(item::Column::Body.eq(""))
            .filter(item::Column::Note.eq(""))
            .into_tuple::<(String, Option<String>)>()
            .all(self.conn())
            .await?
            .into_iter()
            .map(|(id, local_asset_path)| BlankNote {
                id,
                local_asset_path,
            })
            .collect())
    }

    /// Returns a single `ItemRecord` by ID, or `None` if absent.
    pub async fn get_item(&self, id: &str) -> Result<Option<ItemRecord>, DbError> {
        Ok(item::Entity::find_by_id(id.to_owned())
            .one(self.conn())
            .await?
            .map(model_to_record))
    }

    /// Returns the raw body and format of an item.
    pub async fn get_item_content(&self, id: &str) -> Result<ItemContent, DbError> {
        let (id, body, body_format) = item::Entity::find_by_id(id.to_owned())
            .select_only()
            .columns([
                item::Column::Id,
                item::Column::Body,
                item::Column::BodyFormat,
            ])
            .into_tuple::<(String, String, String)>()
            .one(self.conn())
            .await?
            .ok_or_else(|| DbError::NotFound(id.to_owned()))?;
        Ok(ItemContent {
            id,
            body,
            body_format,
        })
    }

    /// Returns sanitized article HTML stored in item metadata, if present.
    pub async fn get_article_html(&self, id: &str) -> Result<Option<String>, DbError> {
        let Some(row) = self
            .conn()
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "SELECT CASE                      WHEN json_valid(metadata) AND json_type(metadata, '$.articleHtml') = 'text'                      THEN json_extract(metadata, '$.articleHtml')                      ELSE NULL                  END                  FROM items WHERE id = ?1",
                [id.to_owned().into()],
            ))
            .await?
        else {
            return Ok(None);
        };
        let html: Option<String> = row.try_get_by_index(0)?;
        Ok(html.filter(|s| !s.is_empty()))
    }

    /// Applies partial updates to an item, preserving untouched fields and merging `metadata_patch`.
    pub async fn update_item(&self, input: UpdateItemInput) -> Result<LibraryCard, DbError> {
        let existing = item::Entity::find_by_id(input.id.clone())
            .one(self.conn())
            .await?
            .ok_or_else(|| DbError::NotFound(input.id.clone()))?;
        let existing_metadata = if input.metadata.is_none() && input.metadata_patch.is_some() {
            Some(existing.metadata.clone())
        } else {
            None
        };

        let mut active: item::ActiveModel = existing.into();
        if let Some(title) = input.title {
            let trimmed = title.trim();
            validate_field_len("title", trimmed, MAX_TITLE_BYTES)?;
            active.title = Set((!trimmed.is_empty()).then(|| trimmed.to_owned()));
        }
        if let Some(description) = input.description {
            validate_field_len("description", &description, MAX_DESCRIPTION_BYTES)?;
            active.description = Set(Some(description));
        }
        if let Some(body) = input.body {
            validate_field_len("body", &body, MAX_BODY_BYTES)?;
            active.body = Set(body);
        }
        if let Some(body_format) = input.body_format {
            validate_field_len("bodyFormat", &body_format, MAX_TITLE_BYTES)?;
            active.body_format = Set(body_format);
        }
        if let Some(note) = input.note {
            validate_field_len("note", &note, MAX_NOTE_BYTES)?;
            active.note = Set(note);
        }
        if let Some(source_url) = input.source_url {
            validate_field_len("sourceUrl", &source_url, MAX_URL_BYTES)?;
            active.source_url = Set(Some(source_url));
        }
        if let Some(source_label) = input.source_label {
            validate_field_len("sourceLabel", &source_label, MAX_TITLE_BYTES)?;
            active.source_label = Set(Some(source_label));
        }
        if let Some(local_asset_path) = input.local_asset_path {
            active.local_asset_path = Set(Some(local_asset_path));
        }
        if let Some(thumbnail_path) = input.thumbnail_path {
            active.thumbnail_path = Set(Some(thumbnail_path));
        }
        if let Some(metadata) = input.metadata {
            active.metadata = Set(serialize_bounded_metadata(&metadata)?);
        } else if let Some(patch) = input.metadata_patch {
            let mut merged = parse_metadata(existing_metadata.as_deref().unwrap_or("{}"));
            for (k, v) in patch {
                if v.is_null() {
                    merged.remove(&k);
                } else {
                    merged.insert(k, v);
                }
            }
            active.metadata = Set(serialize_bounded_metadata(&merged)?);
        }
        active.updated_at = Set(now_millis());
        let updated = active.update(self.conn()).await?;
        Ok(model_to_card(updated))
    }

    /// Archives or restores a single item.
    pub async fn set_archived(&self, id: &str, archived: bool) -> Result<LibraryCard, DbError> {
        self.mark_import_edited(id).await?;
        let existing = item::Entity::find_by_id(id.to_owned())
            .one(self.conn())
            .await?
            .ok_or_else(|| DbError::NotFound(id.to_owned()))?;
        let mut active: item::ActiveModel = existing.into();
        active.archived = Set(i32::from(archived));
        active.updated_at = Set(now_millis());
        let updated = active.update(self.conn()).await?;
        Ok(model_to_card(updated))
    }

    /// Archives or restores multiple items, returning only the cards whose state actually changed.
    pub async fn set_archived_many(
        &self,
        ids: &[String],
        archived: bool,
    ) -> Result<Vec<LibraryCard>, DbError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let target = i32::from(archived);
        let to_change = item::Entity::find()
            .filter(item::Column::Id.is_in(ids.iter().cloned()))
            .filter(item::Column::Archived.ne(target))
            .all(self.conn())
            .await?;

        let now = now_millis();
        let mut moved = Vec::with_capacity(to_change.len());
        for row in to_change {
            self.mark_import_edited(&row.id).await?;
            let mut active: item::ActiveModel = row.into();
            active.archived = Set(target);
            active.updated_at = Set(now);
            let updated = active.update(self.conn()).await?;
            moved.push(model_to_card(updated));
        }
        Ok(moved)
    }

    /// Permanently deletes a single item by ID, along with its files.
    pub async fn delete_item(&self, id: &str) -> Result<(), DbError> {
        let deleted = item::Entity::delete_by_id(id.to_owned())
            .exec(self.conn())
            .await?;
        if deleted.rows_affected > 0 {
            self.purge(&[id.to_owned()]).await?;
        }
        Ok(())
    }

    /// Permanently deletes all archived items and returns the deleted IDs.
    pub async fn delete_archived(&self) -> Result<Vec<String>, DbError> {
        self.delete_where("DELETE FROM items WHERE archived = 1 RETURNING id")
            .await
    }

    async fn delete_where(&self, sql: &str) -> Result<Vec<String>, DbError> {
        let rows = self
            .conn()
            .query_all_raw(Statement::from_string(DbBackend::Sqlite, sql.to_owned()))
            .await?;
        let mut ids = Vec::with_capacity(rows.len());
        for row in rows {
            ids.push(row.try_get_by_index::<String>(0)?);
        }
        self.purge(&ids).await?;
        Ok(ids)
    }

    /// Removes what deleted items leave outside their own rows: Space membership and
    /// `assets/items/<id>/`. Every permanent delete ends here. A folder that a remaining
    /// item still points into is kept.
    async fn purge(&self, ids: &[String]) -> Result<(), DbError> {
        if ids.is_empty() {
            return Ok(());
        }
        for chunk in ids.chunks(500) {
            space_item::Entity::delete_many()
                .filter(space_item::Column::ItemId.is_in(chunk.iter().cloned()))
                .exec(self.conn())
                .await?;
            space_exclusion::Entity::delete_many()
                .filter(space_exclusion::Column::ItemId.is_in(chunk.iter().cloned()))
                .exec(self.conn())
                .await?;
        }

        // An in-memory database has no folder.
        let Some(root) = self.path().parent().filter(|p| !p.as_os_str().is_empty()) else {
            return Ok(());
        };
        let paths = LibraryPaths::new(root);
        let in_use: Vec<(Option<String>, Option<String>)> = item::Entity::find()
            .select_only()
            .column(item::Column::LocalAssetPath)
            .column(item::Column::ThumbnailPath)
            .into_tuple()
            .all(self.conn())
            .await?;
        let in_use: HashSet<&str> = in_use
            .iter()
            .flat_map(|(asset, thumbnail)| [asset, thumbnail])
            .filter_map(|path| {
                path.as_deref()?
                    .strip_prefix("assets/items/")?
                    .split('/')
                    .next()
            })
            .collect();
        for id in ids.iter().filter(|id| !in_use.contains(id.as_str())) {
            let Ok(directory) = paths.item_assets_dir(id) else {
                continue;
            };
            match tokio::fs::remove_dir_all(&directory).await {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                // The item is already gone; a file still open elsewhere must not undo that.
                Err(error) => tracing::warn!(item_id = %id, %error, "item files were not removed"),
            }
        }
        Ok(())
    }

    /// Counts all items marked as onboarding samples.
    pub async fn sample_count(&self) -> Result<u64, DbError> {
        let row = self
            .conn()
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT COUNT(*) FROM items                  WHERE json_valid(metadata) AND json_type(metadata, '$.sample') = 'true'"
                    .to_owned(),
            ))
            .await?;
        let count = row
            .map(|r| r.try_get_by_index::<i64>(0))
            .transpose()?
            .unwrap_or(0);
        Ok(u64::try_from(count).unwrap_or(0))
    }

    /// Deletes all onboarding sample items and returns their IDs.
    pub async fn remove_samples(&self) -> Result<Vec<String>, DbError> {
        self.delete_where(
            "DELETE FROM items \
             WHERE json_valid(metadata) AND json_type(metadata, '$.sample') = 'true' \
             RETURNING id",
        )
        .await
    }
}
