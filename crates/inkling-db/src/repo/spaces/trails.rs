//! Trails: saved searches inkling once kept as Spaces. None can be made any more, but
//! older libraries and backups still hold them until each becomes a Pile of what it found.

use super::SPACE_BATCH_CHUNK;
use crate::entities::{space, space_exclusion, space_item};
use crate::{DbError, LibraryDb};
use inkling_core::now_millis;
use sea_orm::sea_query::OnConflict;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, QueryFilter, Set, TransactionTrait};
use serde::Deserialize;
use std::collections::HashSet;

pub(super) const REGULAR: &str = "regular";
pub(super) const NO_QUERY: &str = "{}";

/// What a Trail searched for, as stored in its row.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct TrailQuery {
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
}

/// A saved search waiting to become a Pile, and the items the person took out of it.
#[derive(Debug, Clone)]
pub struct Trail {
    pub id: String,
    pub name: String,
    pub query: TrailQuery,
    pub excluded: HashSet<String>,
}

impl LibraryDb {
    /// The Trails that have not become Piles yet.
    pub async fn trails(&self) -> Result<Vec<Trail>, DbError> {
        let rows = space::Entity::find()
            .filter(space::Column::Kind.ne(REGULAR))
            .all(self.conn())
            .await?;
        let mut trails = Vec::with_capacity(rows.len());
        for row in rows {
            let excluded = space_exclusion::Entity::find()
                .filter(space_exclusion::Column::SpaceId.eq(&row.id))
                .all(self.conn())
                .await?
                .into_iter()
                .map(|row| row.item_id)
                .collect();
            trails.push(Trail {
                id: row.id,
                name: row.name,
                query: serde_json::from_str(&row.query).unwrap_or_default(),
                excluded,
            });
        }
        Ok(trails)
    }

    /// Makes the Trail `id` a Pile holding `item_ids`, all at once or not at all.
    pub async fn keep_trail_as_pile(&self, id: &str, item_ids: &[String]) -> Result<(), DbError> {
        let txn = self.conn().begin().await?;
        let Some(row) = space::Entity::find_by_id(id.to_owned()).one(&txn).await? else {
            return Ok(());
        };
        let now = now_millis();
        for chunk in item_ids.chunks(SPACE_BATCH_CHUNK) {
            let members = chunk.iter().map(|item_id| space_item::ActiveModel {
                space_id: Set(id.to_owned()),
                item_id: Set(item_id.clone()),
                added_at: Set(now),
            });
            space_item::Entity::insert_many(members)
                .on_conflict(
                    OnConflict::columns([space_item::Column::SpaceId, space_item::Column::ItemId])
                        .do_nothing()
                        .to_owned(),
                )
                .exec_without_returning(&txn)
                .await?;
        }
        space_exclusion::Entity::delete_many()
            .filter(space_exclusion::Column::SpaceId.eq(id))
            .exec(&txn)
            .await?;
        let mut pile: space::ActiveModel = row.into();
        pile.kind = Set(REGULAR.to_owned());
        pile.query = Set(NO_QUERY.to_owned());
        pile.updated_at = Set(now);
        pile.update(&txn).await?;
        txn.commit().await?;
        Ok(())
    }
}
