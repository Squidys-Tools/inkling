//! Finding what the library already has, so that saving it again adds nothing.

use std::collections::HashSet;

use crate::DbError;
use crate::LibraryDb;
use crate::entities::{fingerprint, item};
use crate::repo::mapping::{model_to_detail, parse_metadata};
use inkling_core::{now_millis, url_key};
use inkling_protocol::{CapturedItem, ItemKind};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DbBackend, EntityTrait, QueryFilter,
    QueryOrder, QuerySelect, Select, Set, Statement,
};

/// The metadata key holding the SHA-256 of a saved file's bytes, in hex.
pub const CONTENT_HASH: &str = "contentSha256";

/// The starter cards are removed together, so nothing is ever matched to one.
fn is_sample(item: &item::Model) -> bool {
    parse_metadata(&item.metadata)
        .get("sample")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or_default()
}

/// Whether an item with an address stands for that page: not a starter card, nor a
/// file that was added from there.
fn stands_for_page(item: &item::Model) -> bool {
    !parse_metadata(&item.metadata).contains_key(CONTENT_HASH) && !is_sample(item)
}

fn pages() -> Select<item::Entity> {
    item::Entity::find()
        .filter(item::Column::Kind.is_not_in([ItemKind::Note.as_str(), ItemKind::Quote.as_str()]))
}

impl LibraryDb {
    /// The key of every saved page, the Trash included. For saving many at once, where
    /// [`LibraryDb::find_page`] for each would read the library again every time.
    pub async fn saved_pages(&self) -> Result<HashSet<String>, DbError> {
        Ok(pages()
            .filter(item::Column::SourceUrl.is_not_null())
            .all(self.conn())
            .await?
            .into_iter()
            .filter(stands_for_page)
            .filter_map(|item| item.source_url)
            .map(|url| url_key(&url).unwrap_or(url))
            .collect())
    }

    /// Whether a page is saved under exactly this address.
    pub(super) async fn has_page_at(&self, address: &str) -> Result<bool, DbError> {
        let held = pages()
            .filter(item::Column::SourceUrl.eq(address))
            .all(self.conn())
            .await?;
        Ok(held.iter().any(stands_for_page))
    }

    /// The saved page at this address, however it was written. Notes and quotes
    /// are never pages, and neither is a file that was added.
    pub(super) async fn find_page(&self, address: &str) -> Result<Option<item::Model>, DbError> {
        let pages = pages()
            .order_by_asc(item::Column::Archived)
            .order_by_asc(item::Column::CreatedAt);
        let Some(key) = url_key(address) else {
            return Ok(pages
                .filter(item::Column::SourceUrl.eq(address))
                .one(self.conn())
                .await?);
        };
        let host = key.split(['/', '?', ':']).next().unwrap_or_default();
        // A stored address may spell an international name in its own letters.
        let narrowed = if host.contains("xn--") {
            pages.filter(item::Column::SourceUrl.is_not_null())
        } else {
            pages.filter(item::Column::SourceUrl.contains(host))
        };
        Ok(narrowed.all(self.conn()).await?.into_iter().find(|item| {
            item.source_url.as_deref().and_then(url_key).as_deref() == Some(key.as_str())
                && stands_for_page(item)
        }))
    }

    /// The file or picture saved with exactly these bytes.
    pub async fn find_same_file(&self, sha256: &str) -> Result<Option<CapturedItem>, DbError> {
        let row = self
            .conn()
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Sqlite,
                "SELECT id FROM items \
                 WHERE json_valid(metadata) AND json_extract(metadata, '$.contentSha256') = ? \
                 AND json_type(metadata, '$.sample') IS NOT 'true' \
                 ORDER BY archived, created_at LIMIT 1",
                [sha256.into()],
            ))
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        self.reopen(&row.try_get_by_index::<String>(0)?).await
    }

    /// The picture whose fingerprint passes both tests, cheapest first.
    pub async fn find_same_picture(
        &self,
        coarsely_alike: impl Fn(&[u8]) -> bool + Send,
        grids_alike: impl Fn(&[u8]) -> bool + Send,
    ) -> Result<Option<CapturedItem>, DbError> {
        let coarse: Vec<(String, Vec<u8>)> = fingerprint::Entity::find()
            .select_only()
            .column(fingerprint::Column::ItemId)
            .column(fingerprint::Column::Coarse)
            .into_tuple()
            .all(self.conn())
            .await?;
        let mut best: Option<item::Model> = None;
        for (id, _) in coarse.iter().filter(|(_, held)| coarsely_alike(held)) {
            let grid = fingerprint::Entity::find_by_id(id.clone())
                .one(self.conn())
                .await?;
            if !grid.is_some_and(|held| grids_alike(&held.fingerprint)) {
                continue;
            }
            let Some(found) = item::Entity::find_by_id(id.clone())
                .one(self.conn())
                .await?
            else {
                continue;
            };
            let rank = |item: &item::Model| (item.archived, item.created_at);
            if !is_sample(&found) && best.as_ref().is_none_or(|held| rank(&found) < rank(held)) {
                best = Some(found);
            }
        }
        match best {
            Some(found) => self.reopen(&found.id).await,
            None => Ok(None),
        }
    }

    /// Remembers what a saved picture looks like.
    pub async fn save_fingerprint(
        &self,
        item_id: &str,
        coarse: Vec<u8>,
        grid: Vec<u8>,
    ) -> Result<(), DbError> {
        fingerprint::ActiveModel {
            item_id: Set(item_id.to_owned()),
            coarse: Set(coarse),
            fingerprint: Set(grid),
        }
        .insert(self.conn())
        .await?;
        Ok(())
    }

    /// Takes an item that was saved again out of the Trash; otherwise it is left as it is.
    async fn reopen(&self, id: &str) -> Result<Option<CapturedItem>, DbError> {
        let Some(found) = item::Entity::find_by_id(id.to_owned())
            .one(self.conn())
            .await?
        else {
            return Ok(None);
        };
        let found = if found.archived == 0 {
            found
        } else {
            let mut active: item::ActiveModel = found.into();
            active.archived = Set(0);
            active.updated_at = Set(now_millis());
            active.update(self.conn()).await?
        };
        Ok(Some(CapturedItem {
            detail: model_to_detail(found),
            existing: true,
        }))
    }
}
