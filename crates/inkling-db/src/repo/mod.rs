pub mod items;
pub mod jobs;
pub(crate) mod mapping;

pub use mapping::{
    MAX_BODY_BYTES, MAX_DESCRIPTION_BYTES, MAX_METADATA_JSON_BYTES, MAX_NOTE_BYTES,
    MAX_SPACE_NAME_BYTES, MAX_TITLE_BYTES, MAX_URL_BYTES,
};
pub mod search;
pub mod spaces;

/// Maximum page limit allowed for paginated item, card, and search queries.
pub const MAX_QUERY_LIMIT: u64 = 200;
/// Maximum row offset allowed for offset-paginated database queries.
pub const MAX_QUERY_OFFSET: u64 = 100_000;
/// Maximum number of spaces returned by a single `list_spaces` query or ID batch lookup.
pub const MAX_SPACES_QUERY_LIMIT: u64 = 500;
/// Maximum number of jobs returned by a single job query.
pub const MAX_JOBS_QUERY_LIMIT: u64 = 1_000;

/// Clamps an untrusted query `limit` into `1..=max`.
#[must_use]
pub fn clamp_query_limit(limit: u32, max: u64) -> u64 {
    u64::from(limit).clamp(1, max.max(1))
}

/// Clamps an untrusted query `offset` into `0..=MAX_QUERY_OFFSET`.
#[must_use]
pub fn clamp_query_offset(offset: u64) -> u64 {
    offset.min(MAX_QUERY_OFFSET)
}
