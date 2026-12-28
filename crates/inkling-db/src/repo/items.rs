use crate::entities::{item, space_exclusion, space_item};
use crate::repo::mapping::{
    MAX_BODY_BYTES, MAX_DESCRIPTION_BYTES, MAX_NOTE_BYTES, MAX_TITLE_BYTES, MAX_URL_BYTES,
    decode_cursor, encode_cursor, model_to_card, model_to_detail, model_to_record, parse_metadata,
    serialize_bounded_metadata, validate_field_len,
};
use crate::{DbError, LibraryDb};
use inkling_core::{LibraryPaths, display_source_label, new_id, now_millis};
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput, UpdateItemInput};
use inkling_protocol::{
    CapturedItem, CardPage, CardScope, ItemContent, ItemKind, ItemRecord, KindCount, LibraryCard,
    job_kind,
};
use sea_orm::sea_query::Expr;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, ConnectionTrait, DbBackend, EntityTrait,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, Set, Statement,
};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

use crate::repo::{MAX_QUERY_LIMIT, MAX_SPACES_QUERY_LIMIT, clamp_query_limit, clamp_query_offset};

const MAX_PAGE_LIMIT: u64 = MAX_QUERY_LIMIT;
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
        let id = new_id();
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
            id: Set(new_id()),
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

        if let Some(existing) = item::Entity::find()
            .filter(item::Column::SourceUrl.eq(&trimmed))
            .order_by_asc(item::Column::Archived)
            .order_by_asc(item::Column::CreatedAt)
            .one(self.conn())
            .await?
        {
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
            id: Set(new_id()),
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
            .filter_map(|path| path.as_deref()?.strip_prefix("assets/items/")?.split('/').next())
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

    /// Returns cards by ID preserving requested order and omitting deleted IDs.
    pub async fn cards_by_id(&self, ids: &[String]) -> Result<Vec<LibraryCard>, DbError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let max_ids = usize::try_from(MAX_SPACES_QUERY_LIMIT).unwrap_or(500);
        let ids = &ids[..ids.len().min(max_ids)];
        let mut unique_ids: HashSet<&str> = HashSet::with_capacity(ids.len());
        for id in ids {
            unique_ids.insert(id.as_str());
        }
        let all_distinct = unique_ids.len() == ids.len();

        let rows = item::Entity::find()
            .filter(item::Column::Id.is_in(unique_ids))
            .limit(MAX_SPACES_QUERY_LIMIT)
            .all(self.conn())
            .await?;
        let mut by_id: HashMap<String, LibraryCard> = HashMap::with_capacity(rows.len());
        for row in rows {
            let card = model_to_card(row);
            by_id.insert(card.id.clone(), card);
        }

        let mut out = Vec::with_capacity(ids.len());
        if all_distinct {
            for id in ids {
                if let Some(card) = by_id.remove(id) {
                    out.push(card);
                }
            }
        } else {
            for id in ids {
                if let Some(card) = by_id.get(id) {
                    out.push(card.clone());
                }
            }
        }
        Ok(out)
    }

    /// Keyset-paginated card query for Active, Archived, or Regular Space scopes.
    pub async fn list_cards(
        &self,
        scope: &CardScope,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<CardPage, DbError> {
        let page_size = clamp_query_limit(limit, MAX_PAGE_LIMIT);
        let mut base = item::Entity::find();
        match scope {
            CardScope::Active {} => {
                base = base.filter(item::Column::Archived.eq(0));
            }
            CardScope::Archived {} => {
                base = base.filter(item::Column::Archived.eq(1));
            }
            CardScope::Space { space_id } => {
                let member_ids: Vec<String> = space_item::Entity::find()
                    .select_only()
                    .column(space_item::Column::ItemId)
                    .filter(space_item::Column::SpaceId.eq(space_id))
                    .into_tuple::<String>()
                    .all(self.conn())
                    .await?;
                if member_ids.is_empty() {
                    return Ok(CardPage {
                        cards: Vec::new(),
                        next: None,
                        total: 0,
                    });
                }
                base = base
                    .filter(item::Column::Archived.eq(0))
                    .filter(item::Column::Id.is_in(member_ids));
            }
        }

        let total = base.clone().count(self.conn()).await?;
        let mut page_query = base;
        if let Some(raw_cursor) = cursor
            && let Ok((ts, id)) = decode_cursor(raw_cursor)
            && ts >= 0
        {
            page_query = page_query.filter(
                Condition::any().add(item::Column::UpdatedAt.lt(ts)).add(
                    Condition::all()
                        .add(item::Column::UpdatedAt.eq(ts))
                        .add(item::Column::Id.lt(id)),
                ),
            );
        }

        let mut rows = page_query
            .order_by_desc(item::Column::UpdatedAt)
            .order_by_desc(item::Column::Id)
            .limit(page_size + 1)
            .all(self.conn())
            .await?;

        let has_more = rows.len() as u64 > page_size;
        if has_more {
            rows.truncate(usize::try_from(page_size).unwrap_or(0));
        }
        let next = if has_more {
            rows.last()
                .map(|last| encode_cursor(last.updated_at, &last.id))
        } else {
            None
        };
        let mut cards = Vec::with_capacity(rows.len());
        for row in rows {
            cards.push(model_to_card(row));
        }
        Ok(CardPage { cards, next, total })
    }

    /// Returns unarchived item counts per known `ItemKind`, sorted largest first.
    pub async fn kind_counts(&self) -> Result<Vec<KindCount>, DbError> {
        let rows = self
            .conn()
            .query_all_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT kind, COUNT(*) AS cnt                  FROM items                  WHERE archived = 0                  GROUP BY kind"
                    .to_owned(),
            ))
            .await?;
        let mut counts: HashMap<ItemKind, u64> = HashMap::with_capacity(rows.len());
        for row in rows {
            let raw_kind: String = row.try_get_by_index(0)?;
            let cnt: i64 = row.try_get_by_index(1)?;
            let parsed_cnt = u64::try_from(cnt).unwrap_or(0);
            if parsed_cnt > 0
                && let Some(kind) = ItemKind::parse(&raw_kind)
            {
                *counts.entry(kind).or_insert(0) += parsed_cnt;
            }
        }
        let mut result: Vec<KindCount> = Vec::with_capacity(counts.len());
        for (kind, count) in counts {
            result.push(KindCount { kind, count });
        }
        result.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| a.kind.as_str().cmp(b.kind.as_str()))
        });
        Ok(result)
    }

    /// Alias for [`Self::kind_counts`], returning active (non-archived) counts per `ItemKind`.
    pub async fn get_kind_counts(&self) -> Result<Vec<KindCount>, DbError> {
        self.kind_counts().await
    }

    /// Returns up to `limit` distinct unarchived items in random order.
    pub async fn shuffle(
        &self,
        space_id: Option<&str>,
        limit: u32,
    ) -> Result<Vec<LibraryCard>, DbError> {
        let take = clamp_query_limit(limit, MAX_PAGE_LIMIT);
        let mut query = item::Entity::find().filter(item::Column::Archived.eq(0));
        if let Some(sid) = space_id {
            let member_ids: Vec<String> = space_item::Entity::find()
                .select_only()
                .column(space_item::Column::ItemId)
                .filter(space_item::Column::SpaceId.eq(sid))
                .into_tuple::<String>()
                .all(self.conn())
                .await?;
            if member_ids.is_empty() {
                return Ok(Vec::new());
            }
            query = query.filter(item::Column::Id.is_in(member_ids));
        }
        let rows = query
            .order_by_asc(Expr::cust("RANDOM()"))
            .limit(take)
            .all(self.conn())
            .await?;
        let mut cards = Vec::with_capacity(rows.len());
        for row in rows {
            cards.push(model_to_card(row));
        }
        Ok(cards)
    }

    /// A random draw from `ids`, for a Space whose members are computed rather than stored.
    pub async fn shuffle_among(
        &self,
        ids: &[String],
        limit: u32,
    ) -> Result<Vec<LibraryCard>, DbError> {
        let rows = item::Entity::find()
            .filter(item::Column::Archived.eq(0))
            .filter(item::Column::Id.is_in(ids.iter().map(String::as_str)))
            .order_by_asc(Expr::cust("RANDOM()"))
            .limit(clamp_query_limit(limit, MAX_PAGE_LIMIT))
            .all(self.conn())
            .await?;
        Ok(rows.into_iter().map(model_to_card).collect())
    }

    /// Active items, newest first, of one kind or of any, leaving out `excluded`. Returns
    /// up to `limit` cards and how many match in all.
    pub async fn recent_cards(
        &self,
        kind: Option<ItemKind>,
        excluded: &HashSet<String>,
        limit: u64,
    ) -> Result<(Vec<LibraryCard>, u64), DbError> {
        let mut query = item::Entity::find().filter(item::Column::Archived.eq(0));
        if let Some(kind) = kind {
            query = query.filter(item::Column::Kind.eq(kind.as_str()));
        }
        if !excluded.is_empty() {
            query = query.filter(item::Column::Id.is_not_in(excluded.iter().map(String::as_str)));
        }
        let total = query.clone().count(self.conn()).await?;
        let rows = query
            .order_by_desc(item::Column::UpdatedAt)
            .order_by_desc(item::Column::Id)
            .limit(limit)
            .all(self.conn())
            .await?;
        Ok((rows.into_iter().map(model_to_card).collect(), total))
    }

    /// Lists active items using strictly capped `limit` and `offset` parameters.
    pub async fn list_active_cards_offset(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<LibraryCard>, DbError> {
        let take = clamp_query_limit(limit, MAX_PAGE_LIMIT);
        let skip = clamp_query_offset(offset);
        let rows = item::Entity::find()
            .filter(item::Column::Archived.eq(0))
            .order_by_desc(item::Column::UpdatedAt)
            .order_by_desc(item::Column::Id)
            .limit(take)
            .offset(skip)
            .all(self.conn())
            .await?;
        Ok(rows.into_iter().map(model_to_card).collect())
    }

    pub async fn onboarding_completed(&self) -> Result<bool, DbError> {
        Ok(self.get_setting("onboarding_completed").await?.as_deref() == Some("1"))
    }

    pub async fn complete_onboarding(&self) -> Result<(), DbError> {
        self.set_setting("onboarding_completed", "1").await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_permanent_delete_takes_files_and_memberships_with_it() {
        let root = tempfile::tempdir().expect("root");
        let paths = LibraryPaths::new(root.path());
        paths.ensure_dirs().expect("dirs");
        let db = LibraryDb::open(paths.database()).await.expect("open");

        // One item deleted alone, one with the Trash, one sample, and one whose
        // folder another item still points into.
        let mut ids = Vec::new();
        for title in ["alone", "trashed", "sample", "shared"] {
            let id = db
                .create_note(CreateNoteInput {
                    title: Some(title.to_owned()),
                    body: title.to_owned(),
                    metadata: None,
                    sample: Some(title == "sample"),
                })
                .await
                .expect("note")
                .detail
                .id;
            let folder = paths.item_assets_dir(&id).expect("folder");
            std::fs::create_dir_all(&folder).expect("mkdir");
            std::fs::write(folder.join("file"), title).expect("write");
            ids.push(id);
        }
        let folder = |id: &str| paths.item_assets_dir(id).expect("folder");
        let keeper = db
            .create_note(CreateNoteInput {
                title: Some("keeper".to_owned()),
                body: "keeper".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("keeper")
            .detail
            .id;
        db.conn()
            .execute_unprepared(&format!(
                "UPDATE items SET local_asset_path = 'assets/items/{}/file' WHERE id = '{keeper}'; \
                 INSERT INTO space_items (space_id, item_id, added_at) VALUES ('pile', '{}', 1)",
                ids[3], ids[0]
            ))
            .await
            .expect("arrange");

        db.delete_item(&ids[0]).await.expect("delete");
        assert!(!folder(&ids[0]).exists());
        assert!(folder(&ids[1]).exists());
        assert!(
            space_item::Entity::find()
                .all(db.conn())
                .await
                .expect("members")
                .is_empty()
        );

        db.set_archived(&ids[1], true).await.expect("trash");
        db.set_archived(&ids[3], true).await.expect("trash");
        assert_eq!(db.delete_archived().await.expect("empty").len(), 2);
        assert!(!folder(&ids[1]).exists());
        assert!(folder(&ids[3]).join("file").is_file());

        assert_eq!(db.remove_samples().await.expect("samples").len(), 1);
        assert!(!folder(&ids[2]).exists());
    }

    #[tokio::test]
    async fn crud_pagination_archive_and_samples_work_end_to_end() {
        let db = LibraryDb::open_in_memory().await.expect("open");

        let n1 = db
            .create_note(CreateNoteInput {
                title: Some("First Note".to_owned()),
                body: "hello".to_owned(),
                metadata: None,
                sample: Some(true),
            })
            .await
            .expect("create n1");
        assert!(!n1.existing);

        let q1 = db
            .create_quote(CreateQuoteInput {
                body: "Stay hungry".to_owned(),
                attribution: Some("Example".to_owned()),
                source_url: None,
                metadata: None,
                sample: None,
            })
            .await
            .expect("create q1");

        let u1 = db
            .capture_url(CaptureUrlInput {
                source_url: "https://www.rust-lang.org".to_owned(),
                capture_source: Some("extension".to_owned()),
                title: Some("Rust".to_owned()),
            })
            .await
            .expect("capture u1");
        assert!(!u1.existing);
        assert_eq!(u1.detail.source_label.as_deref(), Some("rust-lang.org"));

        // Duplicate URL capture returns existing item cleanly.
        let u1_dup = db
            .capture_url(CaptureUrlInput {
                source_url: "https://www.rust-lang.org".to_owned(),
                capture_source: None,
                title: None,
            })
            .await
            .expect("dup");
        assert!(u1_dup.existing);
        assert_eq!(u1_dup.detail.id, u1.detail.id);

        // Keyset pagination across 3 items with page size 2.
        let page1 = db
            .list_cards(&CardScope::Active {}, None, 2)
            .await
            .expect("page1");
        assert_eq!(page1.total, 3);
        assert_eq!(page1.cards.len(), 2);
        assert!(page1.next.is_some());

        let page2 = db
            .list_cards(&CardScope::Active {}, page1.next.as_deref(), 2)
            .await
            .expect("page2");
        assert_eq!(page2.cards.len(), 1);
        assert!(page2.next.is_none());

        // Archive & restore batching only reports moved cards.
        let moved = db
            .set_archived_many(&[q1.detail.id.clone(), "missing".to_owned()], true)
            .await
            .expect("archive many");
        assert_eq!(moved.len(), 1);
        assert!(moved[0].archived);

        let deleted_archived = db.delete_archived().await.expect("delete archived");
        assert_eq!(deleted_archived, vec![q1.detail.id]);

        // Sample count and removal.
        assert_eq!(db.sample_count().await.expect("sample count"), 1);
        let removed = db.remove_samples().await.expect("remove samples");
        assert_eq!(removed, vec![n1.detail.id]);
        assert_eq!(db.sample_count().await.expect("sample count after"), 0);
    }

    #[tokio::test]
    async fn list_cards_ignores_malformed_or_negative_cursors_and_clamps_limit() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        for i in 0..3 {
            db.create_note(CreateNoteInput {
                title: Some(format!("Note {i}")),
                body: "body".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("create");
        }

        for bad_cursor in ["", "not-a-cursor", "abc:id_1", ":id_1", "123:", "-42:id_1"] {
            let page = db
                .list_cards(&CardScope::Active {}, Some(bad_cursor), 10)
                .await
                .expect("graceful fallback");
            assert_eq!(page.cards.len(), 3, "cursor={bad_cursor}");
            assert_eq!(page.total, 3);
        }

        // Zero limit clamps to 1; huge limit clamps safely to MAX_PAGE_LIMIT.
        let zero_page = db
            .list_cards(&CardScope::Active {}, None, 0)
            .await
            .expect("zero limit");
        assert_eq!(zero_page.cards.len(), 1);
        assert!(zero_page.next.is_some());

        let large_page = db
            .list_cards(&CardScope::Active {}, None, 10_000)
            .await
            .expect("large limit");
        assert_eq!(large_page.cards.len(), 3);
    }

    #[tokio::test]
    async fn update_item_trims_blank_titles_merges_metadata_and_recovers_corrupt_json() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let mut initial_meta = Map::new();
        initial_meta.insert("keep".to_owned(), Value::String("original".to_owned()));
        initial_meta.insert("removeMe".to_owned(), Value::Bool(true));

        let created = db
            .create_note(CreateNoteInput {
                title: Some("Initial".to_owned()),
                body: "body".to_owned(),
                metadata: Some(initial_meta),
                sample: None,
            })
            .await
            .expect("create");

        // Padded title is trimmed; metadata_patch preserves untouched keys and deletes nulls.
        let mut patch = Map::new();
        patch.insert("added".to_owned(), Value::from(42));
        patch.insert("removeMe".to_owned(), Value::Null);
        let updated = db
            .update_item(UpdateItemInput {
                id: created.detail.id.clone(),
                title: Some("   Trimmed Title   ".to_owned()),
                description: None,
                body: None,
                body_format: None,
                note: None,
                source_url: None,
                source_label: None,
                local_asset_path: None,
                thumbnail_path: None,
                metadata: None,
                metadata_patch: Some(patch),
            })
            .await
            .expect("update 1");
        assert_eq!(updated.title.as_deref(), Some("Trimmed Title"));

        let fetched = db
            .get_item(&created.detail.id)
            .await
            .expect("get")
            .expect("some");
        assert_eq!(
            fetched.detail.metadata.get("keep"),
            Some(&Value::String("original".to_owned()))
        );
        assert_eq!(fetched.detail.metadata.get("added"), Some(&Value::from(42)));
        assert!(!fetched.detail.metadata.contains_key("removeMe"));

        // Blank whitespace-only title clears title to None.
        let cleared = db
            .update_item(UpdateItemInput {
                id: created.detail.id.clone(),
                title: Some("   \t\n  ".to_owned()),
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
            })
            .await
            .expect("clear title");
        assert_eq!(cleared.title, None);

        // Corrupt stored metadata JSON is recovered safely during metadata_patch.
        db.conn()
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "UPDATE items SET metadata = ?1 WHERE id = ?2",
                ["{corrupt-json".into(), created.detail.id.clone().into()],
            ))
            .await
            .expect("corrupt");

        let mut recovery_patch = Map::new();
        recovery_patch.insert("recovered".to_owned(), Value::Bool(true));
        db.update_item(UpdateItemInput {
            id: created.detail.id.clone(),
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
            metadata_patch: Some(recovery_patch),
        })
        .await
        .expect("recover metadata");

        let after = db
            .get_item(&created.detail.id)
            .await
            .expect("get after")
            .expect("some");
        assert_eq!(
            after.detail.metadata.get("recovered"),
            Some(&Value::Bool(true))
        );
    }

    #[tokio::test]
    async fn recapture_existing_url_preserves_original_created_at_timestamp() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let first = db
            .capture_url(CaptureUrlInput {
                source_url: "https://example.com/durable".to_owned(),
                capture_source: Some("cli".to_owned()),
                title: None,
            })
            .await
            .expect("first capture");
        assert!(!first.existing);

        let original_created_at = 1_600_000_000_000_i64;
        db.conn()
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "UPDATE items SET created_at = ?1, updated_at = ?1 WHERE id = ?2",
                [original_created_at.into(), first.detail.id.clone().into()],
            ))
            .await
            .expect("backdate");

        // Re-capturing while active backfills missing title without altering created_at.
        let second = db
            .capture_url(CaptureUrlInput {
                source_url: "https://example.com/durable".to_owned(),
                capture_source: Some("extension".to_owned()),
                title: Some("Durable Article".to_owned()),
            })
            .await
            .expect("second capture");
        assert!(second.existing);
        assert_eq!(second.detail.id, first.detail.id);
        assert_eq!(second.detail.created_at, original_created_at);
        assert_eq!(second.detail.title.as_deref(), Some("Durable Article"));

        // Archiving and re-capturing restores the original item while preserving created_at.
        db.set_archived(&first.detail.id, true)
            .await
            .expect("archive");
        let restored = db
            .capture_url(CaptureUrlInput {
                source_url: "https://example.com/durable".to_owned(),
                capture_source: None,
                title: Some("Ignored Replacement".to_owned()),
            })
            .await
            .expect("restore capture");
        assert!(restored.existing);
        assert_eq!(restored.detail.id, first.detail.id);
        assert!(!restored.detail.archived);
        assert_eq!(restored.detail.created_at, original_created_at);
        assert_eq!(restored.detail.title.as_deref(), Some("Durable Article"));
    }

    #[tokio::test]
    async fn get_kind_counts_excludes_archived_items_and_updates_on_restore() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let n1 = db
            .create_note(CreateNoteInput {
                title: Some("N1".to_owned()),
                body: "one".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("n1");
        let n2 = db
            .create_note(CreateNoteInput {
                title: Some("N2".to_owned()),
                body: "two".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("n2");
        let q1 = db
            .create_quote(CreateQuoteInput {
                body: "Quote".to_owned(),
                attribution: None,
                source_url: None,
                metadata: None,
                sample: None,
            })
            .await
            .expect("q1");

        let initial = db.get_kind_counts().await.expect("initial counts");
        assert_eq!(
            initial,
            vec![
                KindCount {
                    kind: ItemKind::Note,
                    count: 2
                },
                KindCount {
                    kind: ItemKind::Quote,
                    count: 1
                },
            ]
        );

        // Archive one note and the only quote; archived items must be excluded.
        db.set_archived(&n1.detail.id, true).await.expect("arch n1");
        db.set_archived(&q1.detail.id, true).await.expect("arch q1");
        let after_archive = db.get_kind_counts().await.expect("after archive");
        assert_eq!(
            after_archive,
            vec![KindCount {
                kind: ItemKind::Note,
                count: 1
            }]
        );

        // Archiving the last note yields an empty list; restoring brings it back.
        db.set_archived(&n2.detail.id, true).await.expect("arch n2");
        assert_eq!(db.get_kind_counts().await.expect("empty").len(), 0);

        db.set_archived(&n1.detail.id, false)
            .await
            .expect("restore n1");
        let after_restore = db.get_kind_counts().await.expect("after restore");
        assert_eq!(
            after_restore,
            vec![KindCount {
                kind: ItemKind::Note,
                count: 1
            }]
        );
    }

    #[tokio::test]
    async fn cards_by_id_preserves_order_handles_duplicates_and_skips_missing() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let a = db
            .create_note(CreateNoteInput {
                title: Some("Alpha".to_owned()),
                body: "a".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("a");
        let b = db
            .create_note(CreateNoteInput {
                title: Some("Beta".to_owned()),
                body: "b".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("b");

        let distinct = db
            .cards_by_id(&[
                b.detail.id.clone(),
                "missing".to_owned(),
                a.detail.id.clone(),
            ])
            .await
            .expect("distinct");
        let distinct_ids: Vec<&str> = distinct.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            distinct_ids,
            vec![b.detail.id.as_str(), a.detail.id.as_str()]
        );

        let duped = db
            .cards_by_id(&[
                a.detail.id.clone(),
                "missing".to_owned(),
                a.detail.id.clone(),
                b.detail.id.clone(),
            ])
            .await
            .expect("duped");
        let duped_ids: Vec<&str> = duped.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            duped_ids,
            vec![
                a.detail.id.as_str(),
                a.detail.id.as_str(),
                b.detail.id.as_str()
            ]
        );
        assert_eq!(db.cards_by_id(&[]).await.expect("empty").len(), 0);
    }

    #[tokio::test]
    async fn sample_queries_handle_corrupt_json_and_only_match_boolean_true() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let sample_note = db
            .create_note(CreateNoteInput {
                title: Some("Sample".to_owned()),
                body: "s".to_owned(),
                metadata: None,
                sample: Some(true),
            })
            .await
            .expect("sample");
        let mut int_meta = Map::new();
        int_meta.insert("sample".to_owned(), Value::from(1));
        let int_note = db
            .create_note(CreateNoteInput {
                title: Some("IntFlag".to_owned()),
                body: "i".to_owned(),
                metadata: Some(int_meta),
                sample: None,
            })
            .await
            .expect("int");
        let corrupt_note = db
            .create_note(CreateNoteInput {
                title: Some("Corrupt".to_owned()),
                body: "c".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("corrupt");
        db.conn()
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "UPDATE items SET metadata = ?1 WHERE id = ?2",
                ["{broken-json".into(), corrupt_note.detail.id.clone().into()],
            ))
            .await
            .expect("corrupt meta");

        assert_eq!(db.sample_count().await.expect("count"), 1);
        let removed = db.remove_samples().await.expect("remove");
        assert_eq!(removed, vec![sample_note.detail.id]);
        assert_eq!(db.sample_count().await.expect("count after"), 0);
        assert!(
            db.get_item(&int_note.detail.id)
                .await
                .expect("int")
                .is_some()
        );
        assert!(
            db.get_item(&corrupt_note.detail.id)
                .await
                .expect("corrupt")
                .is_some()
        );
    }

    #[tokio::test]
    async fn kind_counts_aggregates_case_variants_ignores_unknown_and_breaks_ties() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let n1 = db
            .create_note(CreateNoteInput {
                title: Some("N1".to_owned()),
                body: "a".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("n1");
        let _q1 = db
            .create_quote(CreateQuoteInput {
                body: "q1".to_owned(),
                attribution: None,
                source_url: None,
                metadata: None,
                sample: None,
            })
            .await
            .expect("q1");
        // Insert a lowercase kind variant and an unknown kind directly.
        db.conn()
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "INSERT INTO items (id, kind, body, body_format, note, ocr_text, metadata, created_at, updated_at, archived, favorite)                  VALUES ('lower-note', 'note', '', 'md', '', '', '{}', 1, 1, 0, 0),                         ('unknown-row', 'Mystery', '', 'md', '', '', '{}', 1, 1, 0, 0)",
                [],
            ))
            .await
            .expect("insert raw");
        let _ = n1;

        let counts = db.kind_counts().await.expect("kind_counts");
        assert_eq!(
            counts,
            vec![
                KindCount {
                    kind: ItemKind::Note,
                    count: 2
                },
                KindCount {
                    kind: ItemKind::Quote,
                    count: 1
                },
            ]
        );
    }

    #[tokio::test]
    async fn narrow_content_and_article_html_queries_handle_valid_empty_and_corrupt_rows() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let mut meta = Map::new();
        meta.insert(
            "articleHtml".to_owned(),
            Value::String("<article>Hello</article>".to_owned()),
        );
        let with_html = db
            .create_note(CreateNoteInput {
                title: Some("Article".to_owned()),
                body: "Markdown body".to_owned(),
                metadata: Some(meta),
                sample: None,
            })
            .await
            .expect("with_html");

        let content = db
            .get_item_content(&with_html.detail.id)
            .await
            .expect("content");
        assert_eq!(content.id, with_html.detail.id);
        assert_eq!(content.body, "Markdown body");
        assert_eq!(content.body_format, "md");
        assert!(matches!(
            db.get_item_content("missing").await,
            Err(DbError::NotFound(_))
        ));

        assert_eq!(
            db.get_article_html(&with_html.detail.id)
                .await
                .expect("html")
                .as_deref(),
            Some("<article>Hello</article>")
        );
        assert_eq!(db.get_article_html("missing").await.expect("missing"), None);

        // Empty string, non-string, and corrupt JSON all yield None safely.
        for bad_meta in [
            r#"{"articleHtml":""}"#,
            r#"{"articleHtml":123}"#,
            "{corrupt",
        ] {
            db.conn()
                .execute_raw(Statement::from_sql_and_values(
                    DbBackend::Sqlite,
                    "UPDATE items SET metadata = ?1 WHERE id = ?2",
                    [bad_meta.into(), with_html.detail.id.clone().into()],
                ))
                .await
                .expect("update meta");
            assert_eq!(
                db.get_article_html(&with_html.detail.id)
                    .await
                    .expect("bad meta"),
                None
            );
        }
    }

    #[tokio::test]
    async fn rejects_oversized_metadata_json_and_field_lengths_before_persisting() {
        use crate::repo::mapping::MAX_METADATA_JSON_BYTES;

        let db = LibraryDb::open_in_memory().await.expect("open");

        let mut huge_meta = Map::new();
        huge_meta.insert(
            "blob".to_owned(),
            Value::String("x".repeat(MAX_METADATA_JSON_BYTES + 1)),
        );
        let meta_err = db
            .create_note(CreateNoteInput {
                title: Some("Too Big".to_owned()),
                body: "ok".to_owned(),
                metadata: Some(huge_meta),
                sample: None,
            })
            .await
            .expect_err("must reject oversized metadata");
        assert!(matches!(meta_err, DbError::InvalidArgument(_)));

        let title_err = db
            .create_note(CreateNoteInput {
                title: Some("t".repeat(MAX_TITLE_BYTES + 1)),
                body: "ok".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect_err("must reject oversized title");
        assert!(matches!(title_err, DbError::InvalidArgument(_)));

        let url_err = db
            .capture_url(CaptureUrlInput {
                source_url: format!("https://example.com/{}", "a".repeat(MAX_URL_BYTES)),
                capture_source: None,
                title: None,
            })
            .await
            .expect_err("must reject oversized url");
        assert!(matches!(url_err, DbError::InvalidArgument(_)));

        let note = db
            .create_note(CreateNoteInput {
                title: Some("Valid".to_owned()),
                body: "ok".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("valid note");
        let mut huge_patch = Map::new();
        huge_patch.insert(
            "blob".to_owned(),
            Value::String("y".repeat(MAX_METADATA_JSON_BYTES + 1)),
        );
        let patch_err = db
            .update_item(UpdateItemInput {
                id: note.detail.id,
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
                metadata_patch: Some(huge_patch),
            })
            .await
            .expect_err("must reject oversized metadata patch");
        assert!(matches!(patch_err, DbError::InvalidArgument(_)));
    }
}
