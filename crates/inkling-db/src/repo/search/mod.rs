use crate::entities::color;
use crate::repo::{MAX_QUERY_LIMIT, clamp_query_limit};
use crate::{DbError, LibraryDb};
use inkling_protocol::LibraryCard;
use sea_orm::sea_query::OnConflict;
use sea_orm::{ConnectionTrait, DbBackend, EntityTrait, Set, Statement};
use std::collections::{HashMap, HashSet};

/// Maximum cards returned by keystroke instant search (rule 2: capped at a screenful).
pub const INSTANT_SEARCH_LIMIT: u32 = 48;

/// The share of an image's pixels a color must cover for the image to count as showing it.
const COLOR_MATCH_COVERAGE: f64 = 0.05;

fn json_list(words: &[&str]) -> String {
    serde_json::Value::from(words.to_vec()).to_string()
}

/// Maximum number of search tokens included in a single FTS5 MATCH expression.
const MAX_FTS_TOKENS: usize = 32;
/// Maximum input byte length scanned when building an FTS5 MATCH expression.
const MAX_FTS_INPUT_BYTES: usize = 512;

fn build_fts_query_ascii(bounded: &str) -> Option<String> {
    let bytes = bounded.as_bytes();
    let len = bytes.len();
    let mut out = String::new();
    let mut count = 0usize;
    let mut i = 0usize;

    while i < len {
        while i < len && !(bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
        {
            i += 1;
        }
        let start = i;
        let mut has_alnum = false;
        while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
        {
            has_alnum |= bytes[i].is_ascii_alphanumeric();
            i += 1;
        }
        if !has_alnum {
            continue;
        }
        let mut tok_start = start;
        let mut tok_end = i;
        while tok_start < tok_end && bytes[tok_start] == b'-' {
            tok_start += 1;
        }
        while tok_end > tok_start && bytes[tok_end - 1] == b'-' {
            tok_end -= 1;
        }
        if tok_start >= tok_end {
            continue;
        }
        if count == 0 {
            out.reserve(len.saturating_add(16));
        } else {
            out.push_str(" AND ");
        }
        out.push('"');
        out.push_str(&bounded[tok_start..tok_end]);
        out.push_str("\"*");
        count += 1;
        if count == MAX_FTS_TOKENS {
            break;
        }
    }
    if count == 0 { None } else { Some(out) }
}

/// Converts raw user input into a safe FTS5 prefix MATCH expression.
///
/// Enforces [`MAX_FTS_INPUT_BYTES`] and [`MAX_FTS_TOKENS`], strips stray leading/trailing
/// hyphens, drops pure-punctuation tokens, and quotes every token so FTS5 reserved
/// keywords (`AND`, `OR`, `NOT`, `NEAR`) are searched as literal text.
pub fn build_fts_query(raw: &str) -> Option<String> {
    let bounded = if raw.len() <= MAX_FTS_INPUT_BYTES {
        raw
    } else {
        &raw[..raw.floor_char_boundary(MAX_FTS_INPUT_BYTES)]
    };
    if bounded.is_ascii() {
        return build_fts_query_ascii(bounded);
    }
    let mut out = String::new();
    let mut count = 0usize;
    for part in bounded.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-') {
        let token = part.trim_matches('-');
        if token.is_empty() || !token.chars().any(char::is_alphanumeric) {
            continue;
        }
        if count == 0 {
            out.reserve(bounded.len().saturating_add(16));
        } else {
            out.push_str(" AND ");
        }
        out.push('"');
        out.push_str(token);
        out.push_str("\"*");
        count += 1;
        if count == MAX_FTS_TOKENS {
            break;
        }
    }
    if count == 0 { None } else { Some(out) }
}

mod vectors;
pub use vectors::{cosine_similarity, decode_vector, encode_vector};
impl LibraryDb {
    /// Runs BM25-ranked FTS5 text search.
    pub async fn search_text(
        &self,
        query: &str,
        limit: u32,
        instant: bool,
    ) -> Result<Vec<LibraryCard>, DbError> {
        let cap = if instant {
            limit.clamp(1, INSTANT_SEARCH_LIMIT)
        } else {
            limit.clamp(1, 200)
        };
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        let Some(fts_expr) = build_fts_query(trimmed) else {
            return Ok(Vec::new());
        };

        let stmt = Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT i.id
             FROM items_fts f
             JOIN items i ON i.rowid = f.rowid
             WHERE items_fts MATCH ?1 AND i.archived = 0
             ORDER BY bm25(items_fts, 10.0, 4.0, 2.0, 6.0, 3.0, 2.0, 3.0), i.updated_at DESC
             LIMIT ?2",
            [fts_expr.into(), i64::from(cap).into()],
        );
        let rows = self.conn().query_all_raw(stmt).await?;
        let mut ids = Vec::with_capacity(rows.len());
        for row in rows {
            ids.push(row.try_get_by_index::<String>(0)?);
        }
        self.cards_by_id(&ids).await
    }

    /// Active items whose pixels show any of `families`: the most families first,
    /// then the most coverage.
    pub async fn cards_showing_colors(
        &self,
        families: &[&str],
        limit: u32,
    ) -> Result<Vec<LibraryCard>, DbError> {
        let stmt = Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT i.id
             FROM items i
             JOIN (SELECT item_id, COUNT(*) AS matched, SUM(coverage) AS coverage
                   FROM item_colors
                   WHERE family IN (SELECT value FROM json_each(?1)) AND coverage >= ?2
                   GROUP BY item_id) c ON c.item_id = i.id
             WHERE i.archived = 0
             ORDER BY c.matched DESC, c.coverage DESC, i.updated_at DESC
             LIMIT ?3",
            [
                json_list(families).into(),
                COLOR_MATCH_COVERAGE.into(),
                i64::try_from(clamp_query_limit(limit, MAX_QUERY_LIMIT))
                    .unwrap_or(i64::MAX)
                    .into(),
            ],
        );
        let rows = self.conn().query_all_raw(stmt).await?;
        let mut ids = Vec::with_capacity(rows.len());
        for row in rows {
            ids.push(row.try_get_by_index::<String>(0)?);
        }
        self.cards_by_id(&ids).await
    }

    /// Which of `families` each of `ids` shows; an item that shows none is left out.
    pub async fn colors_shown(
        &self,
        ids: &[&str],
        families: &[&str],
    ) -> Result<HashMap<String, HashSet<String>>, DbError> {
        let stmt = Statement::from_sql_and_values(
            DbBackend::Sqlite,
            "SELECT item_id, family FROM item_colors
             WHERE coverage >= ?1
               AND family IN (SELECT value FROM json_each(?2))
               AND item_id IN (SELECT value FROM json_each(?3))",
            [
                COLOR_MATCH_COVERAGE.into(),
                json_list(families).into(),
                json_list(ids).into(),
            ],
        );
        let mut shown: HashMap<String, HashSet<String>> = HashMap::new();
        for row in self.conn().query_all_raw(stmt).await? {
            shown
                .entry(row.try_get_by_index(0)?)
                .or_default()
                .insert(row.try_get_by_index(1)?);
        }
        Ok(shown)
    }

    /// Stores a color family coverage score for an item.
    pub async fn upsert_item_color(
        &self,
        item_id: &str,
        family: &str,
        coverage: f64,
    ) -> Result<(), DbError> {
        color::Entity::insert(color::ActiveModel {
            item_id: Set(item_id.to_owned()),
            family: Set(family.to_owned()),
            coverage: Set(coverage),
        })
        .on_conflict(
            OnConflict::columns([color::Column::ItemId, color::Column::Family])
                .update_column(color::Column::Coverage)
                .to_owned(),
        )
        .exec(self.conn())
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
