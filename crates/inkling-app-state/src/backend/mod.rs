//! In-process SQLite persistence bridge (`inkling-db`) and curated demo seed builder.

mod demo_seed;
mod sink;
#[cfg(not(target_arch = "wasm32"))]
mod sqlite;

pub use demo_seed::demo_library_store;
pub use sink::PersistenceSink;
#[cfg(not(target_arch = "wasm32"))]
pub use sqlite::{
    SpaceSnapshot, SqlitePersistenceSink, apply_saved_preferences, arc_sqlite_sink,
    load_saved_theme, snapshot_from_db, snapshot_spaces,
};
