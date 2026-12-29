use super::MAX_PAGE_LIMIT;
use crate::entities::{item, space_item};
use crate::repo::mapping::{decode_cursor, encode_cursor, model_to_card};
use crate::repo::{MAX_SPACES_QUERY_LIMIT, clamp_query_limit, clamp_query_offset};
use crate::{DbError, LibraryDb};
use inkling_protocol::{CardPage, CardScope, ItemKind, KindCount, LibraryCard};
use sea_orm::sea_query::Expr;
use sea_orm::{
    ColumnTrait, Condition, ConnectionTrait, DbBackend, EntityTrait, PaginatorTrait, QueryFilter,
    QueryOrder, QuerySelect, Statement,
};
use std::collections::{HashMap, HashSet};

impl LibraryDb {
    /// The [`LibraryDb::list_cards`] cursor for what follows `card`.
    #[must_use]
    pub fn cursor_after(card: &LibraryCard) -> String {
        encode_cursor(card.updated_at, &card.id)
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
