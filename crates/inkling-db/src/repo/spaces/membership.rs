use super::{SPACE_BATCH_CHUNK, SmartSpace, parse_kind};
use crate::entities::{item, space, space_exclusion, space_item};
use crate::{DbError, LibraryDb};
use inkling_core::now_millis;
use inkling_protocol::SpaceKind;
use sea_orm::sea_query::OnConflict;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, QuerySelect, Set, TransactionTrait,
};
use std::collections::HashSet;

impl LibraryDb {
    /// Adds an item to a Space (removing any prior exclusion).
    pub async fn add_to_space(&self, space_id: &str, item_id: &str) -> Result<bool, DbError> {
        if item::Entity::find_by_id(item_id.to_owned())
            .one(self.conn())
            .await?
            .is_none()
        {
            return Ok(false);
        }
        let already = space_item::Entity::find_by_id((space_id.to_owned(), item_id.to_owned()))
            .one(self.conn())
            .await?
            .is_some();
        space_exclusion::Entity::delete_by_id((space_id.to_owned(), item_id.to_owned()))
            .exec(self.conn())
            .await?;
        if already {
            return Ok(false);
        }
        space_item::ActiveModel {
            space_id: Set(space_id.to_owned()),
            item_id: Set(item_id.to_owned()),
            added_at: Set(now_millis()),
        }
        .insert(self.conn())
        .await?;
        Ok(true)
    }

    /// Removes an item from a Regular Space (or adds an exclusion for a Smart Space).
    pub async fn remove_from_space(&self, space_id: &str, item_id: &str) -> Result<bool, DbError> {
        let Some(sp) = space::Entity::find_by_id(space_id.to_owned())
            .one(self.conn())
            .await?
        else {
            return Ok(false);
        };
        if sp.kind == "smart" {
            if item::Entity::find_by_id(item_id.to_owned())
                .one(self.conn())
                .await?
                .is_none()
            {
                return Ok(false);
            }
            let exists =
                space_exclusion::Entity::find_by_id((space_id.to_owned(), item_id.to_owned()))
                    .one(self.conn())
                    .await?
                    .is_some();
            if exists {
                return Ok(false);
            }
            space_exclusion::ActiveModel {
                space_id: Set(space_id.to_owned()),
                item_id: Set(item_id.to_owned()),
                excluded_at: Set(now_millis()),
            }
            .insert(self.conn())
            .await?;
            return Ok(true);
        }

        let res = space_item::Entity::delete_by_id((space_id.to_owned(), item_id.to_owned()))
            .exec(self.conn())
            .await?;
        Ok(res.rows_affected > 0)
    }

    pub async fn add_many_to_space(
        &self,
        space_id: &str,
        item_ids: &[String],
    ) -> Result<Vec<String>, DbError> {
        if item_ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut seen: HashSet<&str> = HashSet::with_capacity(item_ids.len());
        let mut ordered_unique: Vec<&str> = Vec::with_capacity(item_ids.len());
        for id in item_ids {
            if seen.insert(id.as_str()) {
                ordered_unique.push(id.as_str());
            }
        }

        let txn = self.conn().begin().await?;
        let mut existing_items: HashSet<String> = HashSet::with_capacity(ordered_unique.len());
        for chunk in ordered_unique.chunks(SPACE_BATCH_CHUNK) {
            let found: Vec<String> = item::Entity::find()
                .select_only()
                .column(item::Column::Id)
                .filter(item::Column::Id.is_in(chunk.iter().copied()))
                .into_tuple::<String>()
                .all(&txn)
                .await?;
            existing_items.extend(found);
        }
        if existing_items.is_empty() {
            txn.commit().await?;
            return Ok(Vec::new());
        }

        let valid_ordered: Vec<&str> = ordered_unique
            .into_iter()
            .filter(|id| existing_items.contains(*id))
            .collect();

        let mut already_members: HashSet<String> = HashSet::new();
        for chunk in valid_ordered.chunks(SPACE_BATCH_CHUNK) {
            let found: Vec<String> = space_item::Entity::find()
                .select_only()
                .column(space_item::Column::ItemId)
                .filter(space_item::Column::SpaceId.eq(space_id))
                .filter(space_item::Column::ItemId.is_in(chunk.iter().copied()))
                .into_tuple::<String>()
                .all(&txn)
                .await?;
            already_members.extend(found);
            space_exclusion::Entity::delete_many()
                .filter(space_exclusion::Column::SpaceId.eq(space_id))
                .filter(space_exclusion::Column::ItemId.is_in(chunk.iter().copied()))
                .exec(&txn)
                .await?;
        }

        let now = now_millis();
        let mut changed: Vec<String> = Vec::with_capacity(valid_ordered.len());
        for id in valid_ordered {
            if !already_members.contains(id) {
                changed.push(id.to_owned());
            }
        }

        for chunk in changed.chunks(SPACE_BATCH_CHUNK) {
            let models: Vec<space_item::ActiveModel> = chunk
                .iter()
                .map(|id| space_item::ActiveModel {
                    space_id: Set(space_id.to_owned()),
                    item_id: Set(id.clone()),
                    added_at: Set(now),
                })
                .collect();
            space_item::Entity::insert_many(models)
                .on_conflict(
                    OnConflict::columns([space_item::Column::SpaceId, space_item::Column::ItemId])
                        .do_nothing()
                        .to_owned(),
                )
                .exec_without_returning(&txn)
                .await?;
        }

        txn.commit().await?;
        Ok(changed)
    }

    async fn exclude_many_from_smart_space(
        txn: &sea_orm::DatabaseTransaction,
        space_id: &str,
        ordered_unique: &[&str],
    ) -> Result<Vec<String>, DbError> {
        let mut existing_items: HashSet<String> = HashSet::with_capacity(ordered_unique.len());
        let mut existing_exclusions: HashSet<String> = HashSet::new();
        for chunk in ordered_unique.chunks(SPACE_BATCH_CHUNK) {
            let items_found: Vec<String> = item::Entity::find()
                .select_only()
                .column(item::Column::Id)
                .filter(item::Column::Id.is_in(chunk.iter().copied()))
                .into_tuple::<String>()
                .all(txn)
                .await?;
            existing_items.extend(items_found);

            let excl_found: Vec<String> = space_exclusion::Entity::find()
                .select_only()
                .column(space_exclusion::Column::ItemId)
                .filter(space_exclusion::Column::SpaceId.eq(space_id))
                .filter(space_exclusion::Column::ItemId.is_in(chunk.iter().copied()))
                .into_tuple::<String>()
                .all(txn)
                .await?;
            existing_exclusions.extend(excl_found);
        }

        let changed: Vec<String> = ordered_unique
            .iter()
            .copied()
            .filter(|id| existing_items.contains(*id) && !existing_exclusions.contains(*id))
            .map(str::to_owned)
            .collect();

        let now = now_millis();
        for chunk in changed.chunks(SPACE_BATCH_CHUNK) {
            let models: Vec<space_exclusion::ActiveModel> = chunk
                .iter()
                .map(|id| space_exclusion::ActiveModel {
                    space_id: Set(space_id.to_owned()),
                    item_id: Set(id.clone()),
                    excluded_at: Set(now),
                })
                .collect();
            space_exclusion::Entity::insert_many(models)
                .on_conflict(
                    OnConflict::columns([
                        space_exclusion::Column::SpaceId,
                        space_exclusion::Column::ItemId,
                    ])
                    .do_nothing()
                    .to_owned(),
                )
                .exec_without_returning(txn)
                .await?;
        }
        Ok(changed)
    }

    async fn delete_many_from_regular_space(
        txn: &sea_orm::DatabaseTransaction,
        space_id: &str,
        ordered_unique: &[&str],
    ) -> Result<Vec<String>, DbError> {
        let mut existing_members: HashSet<String> = HashSet::with_capacity(ordered_unique.len());
        for chunk in ordered_unique.chunks(SPACE_BATCH_CHUNK) {
            let found: Vec<String> = space_item::Entity::find()
                .select_only()
                .column(space_item::Column::ItemId)
                .filter(space_item::Column::SpaceId.eq(space_id))
                .filter(space_item::Column::ItemId.is_in(chunk.iter().copied()))
                .into_tuple::<String>()
                .all(txn)
                .await?;
            existing_members.extend(found);
        }

        let changed: Vec<String> = ordered_unique
            .iter()
            .copied()
            .filter(|id| existing_members.contains(*id))
            .map(str::to_owned)
            .collect();

        for chunk in changed.chunks(SPACE_BATCH_CHUNK) {
            space_item::Entity::delete_many()
                .filter(space_item::Column::SpaceId.eq(space_id))
                .filter(space_item::Column::ItemId.is_in(chunk.iter().map(String::as_str)))
                .exec(txn)
                .await?;
        }
        Ok(changed)
    }

    pub async fn remove_many_from_space(
        &self,
        space_id: &str,
        item_ids: &[String],
    ) -> Result<Vec<String>, DbError> {
        if item_ids.is_empty() {
            return Ok(Vec::new());
        }
        let Some(sp) = space::Entity::find_by_id(space_id.to_owned())
            .one(self.conn())
            .await?
        else {
            return Ok(Vec::new());
        };

        let mut seen: HashSet<&str> = HashSet::with_capacity(item_ids.len());
        let ordered_unique: Vec<&str> = item_ids
            .iter()
            .map(String::as_str)
            .filter(|id| seen.insert(*id))
            .collect();

        let txn = self.conn().begin().await?;
        let changed = if sp.kind == "smart" {
            Self::exclude_many_from_smart_space(&txn, space_id, &ordered_unique).await?
        } else {
            Self::delete_many_from_regular_space(&txn, space_id, &ordered_unique).await?
        };
        txn.commit().await?;
        Ok(changed)
    }

    /// Idempotently removes `item_ids` from `space_id`, ignoring absent space or item IDs.
    pub async fn remove_items_from_space(
        &self,
        space_id: &str,
        item_ids: &[String],
    ) -> Result<Vec<String>, DbError> {
        self.remove_many_from_space(space_id, item_ids).await
    }

    pub async fn item_spaces(&self, item_id: &str) -> Result<Vec<String>, DbError> {
        Ok(space_item::Entity::find()
            .filter(space_item::Column::ItemId.eq(item_id))
            .all(self.conn())
            .await?
            .into_iter()
            .map(|r| r.space_id)
            .collect())
    }

    /// What a Smart Space collects, or `None` for a Regular Space or an unknown id.
    ///
    /// A Smart Space has no stored members: `inkling-search` runs this each time it loads.
    pub async fn smart_space(&self, space_id: &str) -> Result<Option<SmartSpace>, DbError> {
        let Some(sp) = space::Entity::find_by_id(space_id.to_owned())
            .one(self.conn())
            .await?
        else {
            return Ok(None);
        };
        if parse_kind(&sp.kind) != SpaceKind::Smart {
            return Ok(None);
        }
        let excluded = space_exclusion::Entity::find()
            .filter(space_exclusion::Column::SpaceId.eq(space_id))
            .all(self.conn())
            .await?
            .into_iter()
            .map(|row| row.item_id)
            .collect();
        Ok(Some(SmartSpace {
            name: sp.name,
            query: serde_json::from_str(&sp.query).unwrap_or_default(),
            excluded,
        }))
    }

    pub async fn item_space_exclusions(&self, item_id: &str) -> Result<Vec<String>, DbError> {
        Ok(space_exclusion::Entity::find()
            .filter(space_exclusion::Column::ItemId.eq(item_id))
            .all(self.conn())
            .await?
            .into_iter()
            .map(|r| r.space_id)
            .collect())
    }
}
