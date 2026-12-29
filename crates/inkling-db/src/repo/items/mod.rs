//! Item repository split into write/CRUD operations, paginated queries, and tests.

mod crud;
mod duplicates;
mod queries;

#[cfg(test)]
mod tests;

pub use crud::{BlankNote, NewFileItem};
pub use duplicates::CONTENT_HASH;

use crate::repo::MAX_QUERY_LIMIT;
const MAX_PAGE_LIMIT: u64 = MAX_QUERY_LIMIT;
