//! Links brought in from another app, and what the person does to them afterwards.

use crate::entities::item;
use crate::repo::mapping::{
    MAX_TITLE_BYTES, MAX_URL_BYTES, parse_metadata, serialize_bounded_metadata, validate_field_len,
};
use crate::{DbError, LibraryDb};
use inkling_core::{display_source_label, now_millis, url_key};
use inkling_protocol::rpc::UpdateItemInput;
use inkling_protocol::{ImportedFrom, ItemKind, LibraryCard, job_kind};
use sea_orm::{ActiveModelTrait, EntityTrait, Set};
use serde_json::{Map, Value, json};
use std::collections::HashSet;

/// Where the last import is recorded, so it can be undone.
const LAST_LINK_IMPORT: &str = "last_link_import";

/// A link from another app's export.
#[derive(Debug, Clone)]
pub struct NewImportedLink {
    pub id: String,
    pub url: String,
    /// The other app's title, which stays. Without one the page's title is filled in.
    pub title: Option<String>,
    /// When it was saved there.
    pub saved_at: i64,
    pub imported: ImportedFrom,
}

/// The import that can still be undone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkImportRecord {
    pub batch: String,
    pub from: String,
    pub at: i64,
}

impl LibraryDb {
    /// Saves one imported link and queues the reading of its page. A page already saved is
    /// left exactly as it is, and `false` returned. `saved` is [`LibraryDb::saved_pages`],
    /// and gains this link.
    pub async fn import_url(
        &self,
        link: NewImportedLink,
        saved: &mut HashSet<String>,
    ) -> Result<bool, DbError> {
        validate_field_len("sourceUrl", &link.url, MAX_URL_BYTES)?;
        let title = link
            .title
            .map(|title| title.trim().to_owned())
            .filter(|title| !title.is_empty() && title.len() <= MAX_TITLE_BYTES);
        // Held until the row is in, so that a page saved meanwhile is not saved again.
        let _intake = self.intake().await;
        let key = url_key(&link.url).unwrap_or_else(|| link.url.clone());
        if !saved.insert(key) || self.has_page_at(&link.url).await? {
            return Ok(false);
        }
        let mut meta = Map::new();
        meta.insert("captureSource".to_owned(), "import".into());
        meta.insert(ImportedFrom::KEY.to_owned(), json!(link.imported));
        let source_label = display_source_label(&link.url);
        let inserted = item::ActiveModel {
            id: Set(link.id),
            kind: Set(ItemKind::Article.as_str().to_owned()),
            title: Set(title),
            description: Set(None),
            body: Set(String::new()),
            body_format: Set("md".to_owned()),
            note: Set(String::new()),
            source_url: Set(Some(link.url)),
            source_label: Set(source_label),
            local_asset_path: Set(None),
            thumbnail_path: Set(None),
            ocr_text: Set(String::new()),
            metadata: Set(serialize_bounded_metadata(&meta)?),
            created_at: Set(link.saved_at),
            updated_at: Set(now_millis()),
            archived: Set(0),
            favorite: Set(0),
        }
        .insert(self.conn())
        .await?;
        self.enqueue_job(&inserted.id, job_kind::EXTRACT_URL, 3)
            .await?;
        Ok(true)
    }

    /// Records `record` as the import that Undo takes back.
    pub async fn record_link_import(&self, record: &LinkImportRecord) -> Result<(), DbError> {
        let value = json!({ "batch": record.batch, "from": record.from, "at": record.at });
        self.set_setting(LAST_LINK_IMPORT, &value.to_string()).await
    }

    /// The last import, if it has not been undone.
    pub async fn last_link_import_record(&self) -> Result<Option<LinkImportRecord>, DbError> {
        let Some(raw) = self.get_setting(LAST_LINK_IMPORT).await? else {
            return Ok(None);
        };
        let value: Value = serde_json::from_str(&raw).unwrap_or_default();
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        let at = value
            .get("at")
            .or_else(|| value.get("importedAt"))
            .and_then(Value::as_i64);
        Ok(match (text("batch"), text("from"), at) {
            (Some(batch), Some(from), Some(at)) if !batch.is_empty() => {
                Some(LinkImportRecord { batch, from, at })
            }
            _ => None,
        })
    }

    /// Drops the record of `batch`, unless a later import has taken its place.
    pub async fn forget_link_import(&self, batch: &str) -> Result<(), DbError> {
        if self
            .last_link_import_record()
            .await?
            .is_some_and(|record| record.batch == batch)
        {
            self.delete_setting(LAST_LINK_IMPORT).await?;
        }
        Ok(())
    }

    /// [`Self::update_item`] for an edit the person made: an imported item they renamed or
    /// wrote on is theirs from then on.
    pub async fn update_item_from_user(
        &self,
        input: UpdateItemInput,
    ) -> Result<LibraryCard, DbError> {
        let existing = item::Entity::find_by_id(input.id.clone())
            .one(self.conn())
            .await?
            .ok_or_else(|| DbError::NotFound(input.id.clone()))?;
        let renamed = input.title.as_deref().is_some_and(|title| {
            title.trim() != existing.title.as_deref().unwrap_or_default().trim()
        });
        let wrote = input
            .note
            .as_ref()
            .is_some_and(|note| *note != existing.note);
        if renamed || wrote {
            self.mark_import_edited(&input.id).await?;
        }
        if renamed || wrote || input.body.is_some() || input.description.is_some() {
            self.keep_sample(&input.id).await?;
        }
        self.update_item(input).await
    }

    /// A sample the person has written in is theirs, so Remove samples leaves it.
    async fn keep_sample(&self, id: &str) -> Result<(), DbError> {
        let Some(row) = item::Entity::find_by_id(id.to_owned())
            .one(self.conn())
            .await?
        else {
            return Ok(());
        };
        let mut meta = parse_metadata(&row.metadata);
        if meta.remove("sample").is_none() {
            return Ok(());
        }
        let mut active: item::ActiveModel = row.into();
        active.metadata = Set(serialize_bounded_metadata(&meta)?);
        active.update(self.conn()).await?;
        Ok(())
    }

    /// Marks an imported item as the person's own. Other items are untouched.
    pub(super) async fn mark_import_edited(&self, id: &str) -> Result<(), DbError> {
        let Some(row) = item::Entity::find_by_id(id.to_owned())
            .one(self.conn())
            .await?
        else {
            return Ok(());
        };
        if !row.metadata.contains("\"imported\"") {
            return Ok(());
        }
        let mut meta = parse_metadata(&row.metadata);
        let Some(imported) = meta
            .get_mut(ImportedFrom::KEY)
            .and_then(Value::as_object_mut)
        else {
            return Ok(());
        };
        imported.insert("edited".to_owned(), Value::Bool(true));
        let mut active: item::ActiveModel = row.into();
        active.metadata = Set(serialize_bounded_metadata(&meta)?);
        active.update(self.conn()).await?;
        Ok(())
    }
}
