use crate::entities::{space, space_exclusion, space_item};
use crate::repo::MAX_SPACES_QUERY_LIMIT;
use crate::repo::mapping::{MAX_SPACE_NAME_BYTES, validate_field_len};
use crate::{DbError, LibraryDb};
use inkling_core::{new_id, now_millis};
use inkling_protocol::rpc::{CreateSpaceInput, UpdateSpaceInput};
use inkling_protocol::{Space, SpaceColor, SpaceKind, SpaceQuery};
use sea_orm::sea_query::OnConflict;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DbBackend, EntityTrait, QueryFilter,
    QueryOrder, QuerySelect, Set, Statement, TransactionTrait,
};
use std::collections::{HashMap, HashSet};

pub(super) const SPACE_BATCH_CHUNK: usize = 200;

/// A Smart Space's saved search, and the items the user took out of it.
#[derive(Debug, Clone)]
pub struct SmartSpace {
    pub name: String,
    pub query: SpaceQuery,
    pub excluded: HashSet<String>,
}

/// Snapshot retained in memory for in-session `restoreSpace` undo.
#[derive(Debug, Clone)]
pub struct DeletedSpaceSnapshot {
    pub space: space::Model,
    pub items: Vec<space_item::Model>,
    pub exclusions: Vec<space_exclusion::Model>,
}

const fn color_to_str(color: SpaceColor) -> &'static str {
    match color {
        SpaceColor::Blue => "blue",
        SpaceColor::Orange => "orange",
        SpaceColor::Green => "green",
        SpaceColor::Pink => "pink",
        SpaceColor::Purple => "purple",
        SpaceColor::Yellow => "yellow",
    }
}

fn parse_color(raw: &str) -> SpaceColor {
    match raw {
        "orange" => SpaceColor::Orange,
        "green" => SpaceColor::Green,
        "pink" => SpaceColor::Pink,
        "purple" => SpaceColor::Purple,
        "yellow" => SpaceColor::Yellow,
        _ => SpaceColor::Blue,
    }
}

const fn kind_to_str(kind: SpaceKind) -> &'static str {
    match kind {
        SpaceKind::Smart => "smart",
        SpaceKind::Regular => "regular",
    }
}

pub(super) fn parse_kind(raw: &str) -> SpaceKind {
    match raw {
        "regular" => SpaceKind::Regular,
        _ => SpaceKind::Smart,
    }
}

fn to_protocol_space(model: space::Model, item_count: Option<u64>) -> Space {
    let query: SpaceQuery = serde_json::from_str(&model.query).unwrap_or_default();
    let kind = parse_kind(&model.kind);
    Space {
        id: model.id,
        name: model.name,
        color: parse_color(&model.color),
        query,
        kind,
        position: model.position,
        created_at: model.created_at,
        updated_at: model.updated_at,
        item_count: if kind == SpaceKind::Regular {
            Some(item_count.unwrap_or(0))
        } else {
            None
        },
    }
}

impl LibraryDb {
    /// Lists all Spaces ordered by `(position ASC, created_at ASC)` with active item counts for regular Spaces.
    pub async fn list_spaces(&self) -> Result<Vec<Space>, DbError> {
        let rows = space::Entity::find()
            .order_by_asc(space::Column::Position)
            .order_by_asc(space::Column::CreatedAt)
            .limit(MAX_SPACES_QUERY_LIMIT)
            .all(self.conn())
            .await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }

        let count_rows = self
            .conn()
            .query_all_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT si.space_id, COUNT(*) AS cnt                  FROM space_items si                  INNER JOIN items i ON i.id = si.item_id                  WHERE i.archived = 0                  GROUP BY si.space_id"
                    .to_owned(),
            ))
            .await?;

        let mut counts: HashMap<String, u64> = HashMap::with_capacity(count_rows.len());
        for row in count_rows {
            let space_id: String = row.try_get_by_index(0)?;
            let cnt: i64 = row.try_get_by_index(1)?;
            counts.insert(space_id, u64::try_from(cnt).unwrap_or(0));
        }

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let count = counts.get(&row.id).copied();
            out.push(to_protocol_space(row, count));
        }
        Ok(out)
    }

    /// Creates a new Smart or Regular Space at the next available position.
    pub async fn create_space(&self, input: CreateSpaceInput) -> Result<Space, DbError> {
        self.create_space_with_id(new_id(), input).await
    }

    /// Creates a new Smart or Regular Space using a caller-supplied unique `id`.
    pub async fn create_space_with_id(
        &self,
        id: String,
        input: CreateSpaceInput,
    ) -> Result<Space, DbError> {
        let name = input.name.trim().to_owned();
        if name.is_empty() {
            return Err(DbError::InvalidArgument(
                "Space name cannot be empty".to_owned(),
            ));
        }
        validate_field_len("name", &name, MAX_SPACE_NAME_BYTES)?;
        // Past the last one, not the count: after a delete the count can tie or pass under it.
        let position = space::Entity::find()
            .order_by_desc(space::Column::Position)
            .one(self.conn())
            .await?
            .map_or(0, |last| last.position.saturating_add(1));
        let now = now_millis();
        let kind = input.kind.unwrap_or(SpaceKind::Smart);
        let color = input.color.unwrap_or(SpaceColor::Blue);
        let query = input.query.unwrap_or_default();

        let inserted = space::ActiveModel {
            id: Set(id),
            name: Set(name),
            color: Set(color_to_str(color).to_owned()),
            query: Set(serde_json::to_string(&query)?),
            kind: Set(kind_to_str(kind).to_owned()),
            position: Set(position),
            created_at: Set(now),
            updated_at: Set(now),
        }
        .insert(self.conn())
        .await?;

        Ok(to_protocol_space(inserted, Some(0)))
    }

    /// Updates a Space's name, color, query, or position without altering its items.
    pub async fn update_space(&self, input: UpdateSpaceInput) -> Result<Space, DbError> {
        let existing = space::Entity::find_by_id(input.id.clone())
            .one(self.conn())
            .await?
            .ok_or_else(|| DbError::NotFound(input.id.clone()))?;

        let mut active: space::ActiveModel = existing.into();
        if let Some(name) = input.name {
            let trimmed = name.trim().to_owned();
            if trimmed.is_empty() {
                return Err(DbError::InvalidArgument(
                    "Space name cannot be empty".to_owned(),
                ));
            }
            validate_field_len("name", &trimmed, MAX_SPACE_NAME_BYTES)?;
            active.name = Set(trimmed);
        }
        if let Some(color) = input.color {
            active.color = Set(color_to_str(color).to_owned());
        }
        if let Some(query) = input.query {
            active.query = Set(serde_json::to_string(&query)?);
        }
        if let Some(position) = input.position {
            active.position = Set(position);
        }
        active.updated_at = Set(now_millis());
        let updated = active.update(self.conn()).await?;

        let count = if updated.kind == "regular" {
            let row = self
                .conn()
                .query_one_raw(Statement::from_sql_and_values(
                    DbBackend::Sqlite,
                    "SELECT COUNT(*)                      FROM space_items si                      INNER JOIN items i ON i.id = si.item_id                      WHERE si.space_id = ?1 AND i.archived = 0",
                    [updated.id.clone().into()],
                ))
                .await?;
            let cnt = row
                .map(|r| r.try_get_by_index::<i64>(0))
                .transpose()?
                .unwrap_or(0);
            Some(u64::try_from(cnt).unwrap_or(0))
        } else {
            None
        };
        Ok(to_protocol_space(updated, count))
    }

    /// Deletes a Space while keeping all its items intact, returning a snapshot for undo.
    pub async fn delete_space(&self, id: &str) -> Result<Option<DeletedSpaceSnapshot>, DbError> {
        let Some(existing) = space::Entity::find_by_id(id.to_owned())
            .one(self.conn())
            .await?
        else {
            return Ok(None);
        };

        let items = space_item::Entity::find()
            .filter(space_item::Column::SpaceId.eq(id))
            .all(self.conn())
            .await?;
        let exclusions = space_exclusion::Entity::find()
            .filter(space_exclusion::Column::SpaceId.eq(id))
            .all(self.conn())
            .await?;

        let txn = self.conn().begin().await?;
        space_item::Entity::delete_many()
            .filter(space_item::Column::SpaceId.eq(id))
            .exec(&txn)
            .await?;
        space_exclusion::Entity::delete_many()
            .filter(space_exclusion::Column::SpaceId.eq(id))
            .exec(&txn)
            .await?;
        space::Entity::delete_by_id(id.to_owned())
            .exec(&txn)
            .await?;
        txn.commit().await?;

        Ok(Some(DeletedSpaceSnapshot {
            space: existing,
            items,
            exclusions,
        }))
    }

    /// Restores a previously deleted Space together with its memberships and exclusions.
    pub async fn restore_space(
        &self,
        snapshot: DeletedSpaceSnapshot,
    ) -> Result<Vec<Space>, DbError> {
        let txn = self.conn().begin().await?;
        space::ActiveModel {
            id: Set(snapshot.space.id),
            name: Set(snapshot.space.name),
            color: Set(snapshot.space.color),
            query: Set(snapshot.space.query),
            kind: Set(snapshot.space.kind),
            position: Set(snapshot.space.position),
            created_at: Set(snapshot.space.created_at),
            updated_at: Set(now_millis()),
        }
        .insert(&txn)
        .await?;

        for chunk in snapshot.items.chunks(SPACE_BATCH_CHUNK) {
            let models: Vec<space_item::ActiveModel> = chunk
                .iter()
                .map(|row| space_item::ActiveModel {
                    space_id: Set(row.space_id.clone()),
                    item_id: Set(row.item_id.clone()),
                    added_at: Set(row.added_at),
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

        for chunk in snapshot.exclusions.chunks(SPACE_BATCH_CHUNK) {
            let models: Vec<space_exclusion::ActiveModel> = chunk
                .iter()
                .map(|row| space_exclusion::ActiveModel {
                    space_id: Set(row.space_id.clone()),
                    item_id: Set(row.item_id.clone()),
                    excluded_at: Set(row.excluded_at),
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
                .exec_without_returning(&txn)
                .await?;
        }

        txn.commit().await?;
        self.list_spaces().await
    }

    /// Atomically puts the Spaces in the order given. Ids that no longer exist are passed over.
    pub async fn reorder_spaces(&self, ids: &[String]) -> Result<(), DbError> {
        let txn = self.conn().begin().await?;
        let now = now_millis();
        for (position, id) in (0_i64..).zip(ids) {
            if let Some(model) = space::Entity::find_by_id(id.clone()).one(&txn).await?
                && model.position != position
            {
                let mut active: space::ActiveModel = model.into();
                active.position = Set(position);
                active.updated_at = Set(now);
                active.update(&txn).await?;
            }
        }
        txn.commit().await?;
        Ok(())
    }

    /// Atomically swaps the ordering positions of two Spaces.
    pub async fn swap_spaces(
        &self,
        first_id: &str,
        second_id: &str,
    ) -> Result<Vec<Space>, DbError> {
        let first = space::Entity::find_by_id(first_id.to_owned())
            .one(self.conn())
            .await?
            .ok_or_else(|| DbError::NotFound(first_id.to_owned()))?;
        let second = space::Entity::find_by_id(second_id.to_owned())
            .one(self.conn())
            .await?
            .ok_or_else(|| DbError::NotFound(second_id.to_owned()))?;

        let txn = self.conn().begin().await?;
        let now = now_millis();
        let pos_a = first.position;
        let pos_b = second.position;

        let mut a: space::ActiveModel = first.into();
        a.position = Set(pos_b);
        a.updated_at = Set(now);
        a.update(&txn).await?;

        let mut b: space::ActiveModel = second.into();
        b.position = Set(pos_a);
        b.updated_at = Set(now);
        b.update(&txn).await?;

        txn.commit().await?;
        self.list_spaces().await
    }
}
