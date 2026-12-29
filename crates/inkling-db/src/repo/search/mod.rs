use crate::entities::color;
use crate::repo::{MAX_QUERY_LIMIT, clamp_query_limit};
use crate::{DbError, LibraryDb};
use inkling_protocol::LibraryCard;
use sea_orm::sea_query::OnConflict;
use sea_orm::{
    ColumnTrait, ConnectionTrait, DbBackend, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
    Set, Statement,
};

/// Maximum cards returned by keystroke instant search (rule 2: capped at a screenful).
pub const INSTANT_SEARCH_LIMIT: u32 = 48;

const COLOR_FAMILIES: [&str; 12] = [
    "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink", "brown", "black",
    "white", "gray",
];

fn normalize_color_family(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim().trim_end_matches(['?', '.', ',', '!']).trim();
    if trimmed.eq_ignore_ascii_case("grey") {
        return Some("gray");
    }
    COLOR_FAMILIES
        .iter()
        .copied()
        .find(|&f| trimmed.eq_ignore_ascii_case(f))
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
    /// Runs BM25-ranked FTS5 text search (with optional color-family matching when non-instant).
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

        // Non-instant single-word color queries search `item_colors` via SeaORM.
        if !instant && let Some(family) = normalize_color_family(trimmed) {
            let color_hits = self.search_by_color(family, cap).await?;
            if !color_hits.is_empty() {
                return Ok(color_hits);
            }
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

    /// Searches active items matching a named color family ordered by pixel coverage.
    pub async fn search_by_color(
        &self,
        family: &str,
        limit: u32,
    ) -> Result<Vec<LibraryCard>, DbError> {
        let hits = color::Entity::find()
            .filter(color::Column::Family.eq(family))
            .order_by_desc(color::Column::Coverage)
            .limit(clamp_query_limit(limit, MAX_QUERY_LIMIT))
            .all(self.conn())
            .await?;
        let ids: Vec<String> = hits.into_iter().map(|h| h.item_id).collect();
        let cards = self.cards_by_id(&ids).await?;
        Ok(cards.into_iter().filter(|c| !c.archived).collect())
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
