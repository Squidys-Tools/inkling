use crate::entities::{item, space, space_exclusion, space_item};
use crate::repo::mapping::model_to_card;
use crate::repo::mapping::{MAX_SPACE_NAME_BYTES, validate_field_len};
use crate::repo::{MAX_QUERY_LIMIT, MAX_SPACES_QUERY_LIMIT, clamp_query_limit};
use crate::{DbError, LibraryDb};
use inkling_core::{new_id, now_millis};
use inkling_protocol::rpc::{CreateSpaceInput, UpdateSpaceInput};
use inkling_protocol::{LibraryCard, Space, SpaceColor, SpaceKind, SpaceQuery};
use sea_orm::sea_query::OnConflict;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DbBackend, EntityTrait, PaginatorTrait,
    QueryFilter, QueryOrder, QuerySelect, Set, Statement, TransactionTrait,
};
use std::collections::{HashMap, HashSet};

const SPACE_BATCH_CHUNK: usize = 200;

/// Snapshot retained in memory for in-session `restoreSpace` undo.
#[derive(Debug, Clone)]
pub struct DeletedSpaceSnapshot {
    pub space: space::Model,
    pub items: Vec<space_item::Model>,
    pub exclusions: Vec<space_exclusion::Model>,
}

fn color_to_str(color: SpaceColor) -> &'static str {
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

fn kind_to_str(kind: SpaceKind) -> &'static str {
    match kind {
        SpaceKind::Smart => "smart",
        SpaceKind::Regular => "regular",
    }
}

fn parse_kind(raw: &str) -> SpaceKind {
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
        let name = input.name.trim().to_owned();
        if name.is_empty() {
            return Err(DbError::InvalidArgument(
                "Space name cannot be empty".to_owned(),
            ));
        }
        validate_field_len("name", &name, MAX_SPACE_NAME_BYTES)?;
        let existing_count = space::Entity::find().count(self.conn()).await?;
        let position = i64::try_from(existing_count).unwrap_or(i64::MAX);
        let now = now_millis();
        let kind = input.kind.unwrap_or(SpaceKind::Smart);
        let color = input.color.unwrap_or(SpaceColor::Blue);
        let query = input.query.unwrap_or_default();

        let inserted = space::ActiveModel {
            id: Set(new_id()),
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
        let mut ordered_unique: Vec<&str> = Vec::with_capacity(item_ids.len());
        for id in item_ids {
            if seen.insert(id.as_str()) {
                ordered_unique.push(id.as_str());
            }
        }

        let txn = self.conn().begin().await?;
        let mut changed: Vec<String> = Vec::with_capacity(ordered_unique.len());

        if sp.kind == "smart" {
            let mut existing_items: HashSet<String> = HashSet::with_capacity(ordered_unique.len());
            let mut existing_exclusions: HashSet<String> = HashSet::new();
            for chunk in ordered_unique.chunks(SPACE_BATCH_CHUNK) {
                let items_found: Vec<String> = item::Entity::find()
                    .select_only()
                    .column(item::Column::Id)
                    .filter(item::Column::Id.is_in(chunk.iter().copied()))
                    .into_tuple::<String>()
                    .all(&txn)
                    .await?;
                existing_items.extend(items_found);

                let excl_found: Vec<String> = space_exclusion::Entity::find()
                    .select_only()
                    .column(space_exclusion::Column::ItemId)
                    .filter(space_exclusion::Column::SpaceId.eq(space_id))
                    .filter(space_exclusion::Column::ItemId.is_in(chunk.iter().copied()))
                    .into_tuple::<String>()
                    .all(&txn)
                    .await?;
                existing_exclusions.extend(excl_found);
            }
            for id in ordered_unique {
                if existing_items.contains(id) && !existing_exclusions.contains(id) {
                    changed.push(id.to_owned());
                }
            }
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
                    .exec_without_returning(&txn)
                    .await?;
            }
        } else {
            let mut existing_members: HashSet<String> =
                HashSet::with_capacity(ordered_unique.len());
            for chunk in ordered_unique.chunks(SPACE_BATCH_CHUNK) {
                let found: Vec<String> = space_item::Entity::find()
                    .select_only()
                    .column(space_item::Column::ItemId)
                    .filter(space_item::Column::SpaceId.eq(space_id))
                    .filter(space_item::Column::ItemId.is_in(chunk.iter().copied()))
                    .into_tuple::<String>()
                    .all(&txn)
                    .await?;
                existing_members.extend(found);
            }
            for id in ordered_unique {
                if existing_members.contains(id) {
                    changed.push(id.to_owned());
                }
            }
            for chunk in changed.chunks(SPACE_BATCH_CHUNK) {
                space_item::Entity::delete_many()
                    .filter(space_item::Column::SpaceId.eq(space_id))
                    .filter(space_item::Column::ItemId.is_in(chunk.iter().map(String::as_str)))
                    .exec(&txn)
                    .await?;
            }
        }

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

    /// Evaluates a Smart Space query against active (non-archived) items,
    /// matching `query.kind` case-insensitively and honoring space exclusions.
    pub async fn query_smart_space(
        &self,
        space_id: &str,
        limit: u32,
    ) -> Result<Vec<LibraryCard>, DbError> {
        let Some(sp) = space::Entity::find_by_id(space_id.to_owned())
            .one(self.conn())
            .await?
        else {
            return Ok(Vec::new());
        };
        if parse_kind(&sp.kind) != SpaceKind::Smart {
            return Ok(Vec::new());
        }

        let query: SpaceQuery = serde_json::from_str(&sp.query).unwrap_or_default();
        let excluded: HashSet<String> = space_exclusion::Entity::find()
            .filter(space_exclusion::Column::SpaceId.eq(space_id))
            .all(self.conn())
            .await?
            .into_iter()
            .map(|row| row.item_id)
            .collect();

        let kind_filter = query
            .kind
            .as_deref()
            .map(str::trim)
            .filter(|k| !k.is_empty());
        let text_filter = query
            .text
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty());

        let cap = usize::try_from(clamp_query_limit(limit, MAX_QUERY_LIMIT)).unwrap_or(200);

        let candidates: Vec<LibraryCard> = if let Some(text) = text_filter {
            self.search_text(text, 200, false).await?
        } else {
            item::Entity::find()
                .filter(item::Column::Archived.eq(0))
                .order_by_desc(item::Column::UpdatedAt)
                .order_by_desc(item::Column::Id)
                .all(self.conn())
                .await?
                .into_iter()
                .map(model_to_card)
                .collect()
        };

        Ok(candidates
            .into_iter()
            .filter(|card| !card.archived && !excluded.contains(&card.id))
            .filter(|card| {
                kind_filter.is_none_or(|expected| card.kind.eq_ignore_ascii_case(expected))
            })
            .take(cap)
            .collect())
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

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_protocol::rpc::CreateNoteInput;

    #[tokio::test]
    async fn spaces_lifecycle_keeps_items_and_restores_atomically() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let note = db
            .create_note(CreateNoteInput {
                title: Some("Design".to_owned()),
                body: "tokens".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");

        let s1 = db
            .create_space(CreateSpaceInput {
                name: "Reading".to_owned(),
                color: Some(SpaceColor::Green),
                query: None,
                kind: Some(SpaceKind::Regular),
            })
            .await
            .expect("s1");
        let s2 = db
            .create_space(CreateSpaceInput {
                name: "Videos".to_owned(),
                color: Some(SpaceColor::Purple),
                query: Some(SpaceQuery {
                    text: None,
                    kind: Some("Video".to_owned()),
                }),
                kind: Some(SpaceKind::Smart),
            })
            .await
            .expect("s2");

        let added = db
            .add_many_to_space(&s1.id, &[note.detail.id.clone(), "missing".to_owned()])
            .await
            .expect("add many");
        assert_eq!(added, vec![note.detail.id.clone()]);
        assert_eq!(
            db.item_spaces(&note.detail.id).await.expect("spaces"),
            vec![s1.id.clone()]
        );

        let swapped = db.swap_spaces(&s1.id, &s2.id).await.expect("swap");
        assert_eq!(swapped[0].id, s2.id);
        assert_eq!(swapped[1].id, s1.id);
        assert_eq!(swapped[1].item_count, Some(1));

        let snap = db
            .delete_space(&s1.id)
            .await
            .expect("delete")
            .expect("snapshot");
        // Deleting a Space keeps its items intact!
        assert!(db.get_item(&note.detail.id).await.expect("get").is_some());

        let restored = db.restore_space(snap).await.expect("restore");
        assert_eq!(restored.len(), 2);
        assert_eq!(
            db.item_spaces(&note.detail.id).await.expect("restored"),
            vec![s1.id]
        );
    }

    #[tokio::test]
    async fn smart_space_excludes_archived_and_matches_kind_case_insensitively() {
        use inkling_protocol::rpc::CreateQuoteInput;

        let db = LibraryDb::open_in_memory().await.expect("open");
        let active_note = db
            .create_note(CreateNoteInput {
                title: Some("Rust Design".to_owned()),
                body: "systems notes".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("active note");
        let archived_note = db
            .create_note(CreateNoteInput {
                title: Some("Old Rust Draft".to_owned()),
                body: "systems notes archived".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("archived note");
        db.set_archived(&archived_note.detail.id, true)
            .await
            .expect("archive");

        let excluded_note = db
            .create_note(CreateNoteInput {
                title: Some("Muted Rust Note".to_owned()),
                body: "systems notes excluded".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("excluded note");

        let _quote = db
            .create_quote(CreateQuoteInput {
                body: "Rust systems quote".to_owned(),
                attribution: Some("Author".to_owned()),
                source_url: None,
                metadata: None,
                sample: None,
            })
            .await
            .expect("quote");

        // Lowercase "note" must match stored "Note" kind case-insensitively.
        let smart = db
            .create_space(CreateSpaceInput {
                name: "Rust Notes".to_owned(),
                color: Some(SpaceColor::Blue),
                query: Some(SpaceQuery {
                    text: Some("systems".to_owned()),
                    kind: Some("nOtE".to_owned()),
                }),
                kind: Some(SpaceKind::Smart),
            })
            .await
            .expect("smart space");

        db.remove_from_space(&smart.id, &excluded_note.detail.id)
            .await
            .expect("exclude");

        let cards = db
            .query_smart_space(&smart.id, 50)
            .await
            .expect("query smart space");
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].id, active_note.detail.id);
    }

    #[tokio::test]
    async fn delete_space_and_remove_items_from_space_are_idempotent_on_absent_ids() {
        let db = LibraryDb::open_in_memory().await.expect("open");

        // Deleting an unknown space returns Ok(None) cleanly.
        assert!(
            db.delete_space("nonexistent-space")
                .await
                .expect("absent delete")
                .is_none()
        );

        let regular = db
            .create_space(CreateSpaceInput {
                name: "Regular".to_owned(),
                color: None,
                query: None,
                kind: Some(SpaceKind::Regular),
            })
            .await
            .expect("regular");
        let smart = db
            .create_space(CreateSpaceInput {
                name: "Smart".to_owned(),
                color: None,
                query: None,
                kind: Some(SpaceKind::Smart),
            })
            .await
            .expect("smart");
        let note = db
            .create_note(CreateNoteInput {
                title: Some("Item".to_owned()),
                body: "body".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");

        db.add_to_space(&regular.id, &note.detail.id)
            .await
            .expect("add");

        // Removing a mix of present, duplicate, and absent item IDs succeeds idempotently.
        let removed_regular = db
            .remove_items_from_space(
                &regular.id,
                &[
                    note.detail.id.clone(),
                    note.detail.id.clone(),
                    "missing-item".to_owned(),
                ],
            )
            .await
            .expect("remove regular");
        assert_eq!(removed_regular, vec![note.detail.id.clone()]);
        assert_eq!(
            db.remove_items_from_space(&regular.id, std::slice::from_ref(&note.detail.id))
                .await
                .expect("second remove regular")
                .len(),
            0
        );

        // Smart space ignores absent item IDs instead of triggering a foreign-key error.
        let removed_smart = db
            .remove_items_from_space(
                &smart.id,
                &["missing-item".to_owned(), note.detail.id.clone()],
            )
            .await
            .expect("remove smart");
        assert_eq!(removed_smart, vec![note.detail.id.clone()]);
        assert_eq!(
            db.remove_items_from_space(&smart.id, std::slice::from_ref(&note.detail.id))
                .await
                .expect("second remove smart")
                .len(),
            0
        );

        // Removing from an absent space is also a no-op.
        assert_eq!(
            db.remove_items_from_space("missing-space", &[note.detail.id])
                .await
                .expect("missing space")
                .len(),
            0
        );

        // Deleting an existing space twice returns Some first, then None.
        assert!(db.delete_space(&regular.id).await.expect("del 1").is_some());
        assert!(db.delete_space(&regular.id).await.expect("del 2").is_none());
    }

    #[tokio::test]
    async fn list_spaces_and_update_space_count_only_active_items_via_sql_join() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let n1 = db
            .create_note(CreateNoteInput {
                title: Some("Active 1".to_owned()),
                body: "a".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("n1");
        let n2 = db
            .create_note(CreateNoteInput {
                title: Some("Active 2".to_owned()),
                body: "b".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("n2");
        let archived = db
            .create_note(CreateNoteInput {
                title: Some("Archived".to_owned()),
                body: "c".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("archived");
        db.set_archived(&archived.detail.id, true)
            .await
            .expect("archive");

        let reg_populated = db
            .create_space(CreateSpaceInput {
                name: "Populated".to_owned(),
                color: Some(SpaceColor::Blue),
                query: None,
                kind: Some(SpaceKind::Regular),
            })
            .await
            .expect("reg_populated");
        let reg_empty = db
            .create_space(CreateSpaceInput {
                name: "Empty".to_owned(),
                color: Some(SpaceColor::Green),
                query: None,
                kind: Some(SpaceKind::Regular),
            })
            .await
            .expect("reg_empty");
        let smart = db
            .create_space(CreateSpaceInput {
                name: "Smart".to_owned(),
                color: Some(SpaceColor::Purple),
                query: None,
                kind: Some(SpaceKind::Smart),
            })
            .await
            .expect("smart");

        db.add_many_to_space(
            &reg_populated.id,
            &[n1.detail.id, n2.detail.id, archived.detail.id],
        )
        .await
        .expect("add");

        let spaces = db.list_spaces().await.expect("list_spaces");
        assert_eq!(spaces.len(), 3);
        assert_eq!(spaces[0].id, reg_populated.id);
        assert_eq!(spaces[0].item_count, Some(2));
        assert_eq!(spaces[1].id, reg_empty.id);
        assert_eq!(spaces[1].item_count, Some(0));
        assert_eq!(spaces[2].id, smart.id);
        assert_eq!(spaces[2].item_count, None);

        let updated = db
            .update_space(UpdateSpaceInput {
                id: reg_populated.id.clone(),
                name: Some("Populated Renamed".to_owned()),
                color: None,
                query: None,
                position: None,
            })
            .await
            .expect("update_space");
        assert_eq!(updated.item_count, Some(2));
    }

    #[tokio::test]
    async fn batch_space_membership_preserves_order_clears_exclusions_and_is_idempotent() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        let mut ids = Vec::new();
        for idx in 0..5 {
            let note = db
                .create_note(CreateNoteInput {
                    title: Some(format!("N{idx}")),
                    body: "b".to_owned(),
                    metadata: None,
                    sample: None,
                })
                .await
                .expect("note");
            ids.push(note.detail.id);
        }
        let regular = db
            .create_space(CreateSpaceInput {
                name: "BatchReg".to_owned(),
                color: None,
                query: None,
                kind: Some(SpaceKind::Regular),
            })
            .await
            .expect("reg");

        let added = db
            .add_many_to_space(
                &regular.id,
                &[
                    ids[2].clone(),
                    "missing".to_owned(),
                    ids[0].clone(),
                    ids[2].clone(),
                    ids[4].clone(),
                ],
            )
            .await
            .expect("batch add");
        assert_eq!(added, vec![ids[2].clone(), ids[0].clone(), ids[4].clone()]);

        // Re-adding already-present items plus a new one only reports the new item.
        let second = db
            .add_many_to_space(&regular.id, &[ids[0].clone(), ids[1].clone()])
            .await
            .expect("second add");
        assert_eq!(second, vec![ids[1].clone()]);

        let removed = db
            .remove_many_from_space(
                &regular.id,
                &[
                    ids[4].clone(),
                    "missing".to_owned(),
                    ids[0].clone(),
                    ids[4].clone(),
                ],
            )
            .await
            .expect("batch remove");
        assert_eq!(removed, vec![ids[4].clone(), ids[0].clone()]);

        let spaces = db.list_spaces().await.expect("list");
        assert_eq!(spaces[0].item_count, Some(2));
    }
}
