//! Space repository split into CRUD operations, membership, the Trails left in older
//! libraries, and tests.

mod crud;
mod membership;
mod trails;

#[cfg(test)]
mod tests;

pub use crud::DeletedSpaceSnapshot;
pub use trails::{Trail, TrailQuery};

use crud::SPACE_BATCH_CHUNK;
