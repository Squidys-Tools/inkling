//! Space repository split into CRUD operations, membership/exclusions, and tests.

mod crud;
mod membership;

#[cfg(test)]
mod tests;

pub use crud::{DeletedSpaceSnapshot, SmartSpace};

use crud::{SPACE_BATCH_CHUNK, parse_kind};
