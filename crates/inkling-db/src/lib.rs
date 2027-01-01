//! Async `SeaORM` 2.0 storage engine for inkling:
//! typed entities, structured schema migrations, WAL-tuned SQLite connection pool,
//! and FTS5 indexing.

mod check;
pub mod entities;
pub mod error;
pub mod migration;
pub mod repo;
mod search_index;

pub use check::{LibraryCheck, check_library};
pub use error::DbError;
pub use migration::Migrator;

use entities::{item, setting};
use inkling_protocol::LibraryStatus;
use sea_orm::sea_query::OnConflict;
use sea_orm::sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous,
};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, DbBackend, DbErr, EntityTrait,
    PaginatorTrait, QueryFilter, Set, SqlxSqliteConnector, Statement,
};
use sea_orm_migration::MigratorTrait;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

/// Current logical schema version exposed in `LibraryStatus`.
pub const CURRENT_SCHEMA_VERSION: u32 = 3;
/// Busy timeout applied to every pooled SQLite connection.
const SQLITE_BUSY_TIMEOUT: Duration = Duration::from_millis(5_000);
/// Per-connection SQLite page cache budget in KiB (negative value = KiB).
const SQLITE_CACHE_SIZE: &str = "-64000";
/// Memory-mapped I/O window in bytes (256 MiB) for persistent databases.
const SQLITE_MMAP_SIZE: &str = "268435456";
/// Upper bound on persistent WAL/journal file retention after checkpoint (64 MiB).
const SQLITE_JOURNAL_SIZE_LIMIT: &str = "67108864";
/// WAL auto-checkpoint threshold in pages.
const SQLITE_WAL_AUTOCHECKPOINT: &str = "1000";

/// Copies the SQLite database at `source` into the new file `destination`, reading it
/// without writing to it. Committed rows still in its `-wal` file come along.
pub async fn snapshot_database(source: &Path, destination: &Path) -> Result<(), DbError> {
    let destination = destination
        .to_str()
        .ok_or_else(|| DbError::InvalidArgument("snapshot path is not UTF-8".to_owned()))?;
    let conn = open_read_only(source).await?;
    conn.execute_raw(Statement::from_sql_and_values(
        DbBackend::Sqlite,
        "VACUUM INTO ?1",
        [destination.into()],
    ))
    .await?;
    conn.close().await?;
    Ok(())
}

/// Opens a database this app did not make, such as an earlier inkling's, without
/// migrating or writing to it.
pub async fn open_read_only(path: &Path) -> Result<DatabaseConnection, DbError> {
    let connect_opts = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .busy_timeout(SQLITE_BUSY_TIMEOUT);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(connect_opts)
        .await
        .map_err(|err| DbErr::Custom(err.to_string()))?;
    Ok(SqlxSqliteConnector::from_sqlx_sqlite_pool(pool))
}

/// Async `SeaORM`-backed handle to a single inkling SQLite library.
#[derive(Debug, Clone)]
pub struct LibraryDb {
    path: PathBuf,
    conn: DatabaseConnection,
    fts5_enabled: bool,
    intake: std::sync::Arc<tokio::sync::Mutex<()>>,
}

impl LibraryDb {
    /// Opens or creates a persistent SQLite database using `SeaORM` and runs migrations.
    ///
    /// Configures `foreign_keys = ON`, `busy_timeout = 5000`, WAL mode, and cache pragmas
    /// via [`SqliteConnectOptions`] so every connection in the pool enforces them.
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, DbError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let connect_opts = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true)
            .foreign_keys(true)
            .busy_timeout(SQLITE_BUSY_TIMEOUT)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .pragma("temp_store", "MEMORY")
            .pragma("cache_size", SQLITE_CACHE_SIZE)
            .pragma("mmap_size", SQLITE_MMAP_SIZE)
            .pragma("journal_size_limit", SQLITE_JOURNAL_SIZE_LIMIT)
            .pragma("wal_autocheckpoint", SQLITE_WAL_AUTOCHECKPOINT);
        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .min_connections(1)
            .connect_with(connect_opts)
            .await
            .map_err(|err| DbErr::Custom(err.to_string()))?;
        let conn = SqlxSqliteConnector::from_sqlx_sqlite_pool(pool);
        Self::initialize(path, conn).await
    }

    /// Opens an in-memory SQLite database via `SeaORM` for isolated async tests.
    pub async fn open_in_memory() -> Result<Self, DbError> {
        let connect_opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .map_err(|err| DbErr::Custom(err.to_string()))?
            .foreign_keys(true)
            .busy_timeout(SQLITE_BUSY_TIMEOUT)
            .pragma("temp_store", "MEMORY")
            .pragma("cache_size", SQLITE_CACHE_SIZE);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .min_connections(1)
            .connect_with(connect_opts)
            .await
            .map_err(|err| DbErr::Custom(err.to_string()))?;
        let conn = SqlxSqliteConnector::from_sqlx_sqlite_pool(pool);
        Self::initialize(PathBuf::from(":memory:"), conn).await
    }

    async fn initialize(path: PathBuf, conn: DatabaseConnection) -> Result<Self, DbError> {
        Migrator::up(&conn, None).await?;
        search_index::ensure(&conn).await?;
        conn.execute_raw(Statement::from_string(
            DbBackend::Sqlite,
            "PRAGMA optimize;".to_owned(),
        ))
        .await?;
        Ok(Self {
            path,
            conn,
            fts5_enabled: true,
            intake: std::sync::Arc::default(),
        })
    }

    /// Held while something is looked for and then saved, so that it is saved once.
    pub async fn intake(&self) -> tokio::sync::OwnedMutexGuard<()> {
        std::sync::Arc::clone(&self.intake).lock_owned().await
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub const fn conn(&self) -> &DatabaseConnection {
        &self.conn
    }

    pub const fn fts5_enabled(&self) -> bool {
        self.fts5_enabled
    }

    /// Reads an application setting via `SeaORM` entity lookup.
    pub async fn get_setting(&self, key: &str) -> Result<Option<String>, DbError> {
        Ok(setting::Entity::find_by_id(key.to_owned())
            .one(&self.conn)
            .await?
            .map(|row| row.value))
    }

    /// Upserts an application setting via `SeaORM` `OnConflict`.
    pub async fn set_setting(&self, key: &str, value: &str) -> Result<(), DbError> {
        let trimmed_key = key.trim();
        if trimmed_key.is_empty() {
            return Err(DbError::InvalidArgument(
                "setting key cannot be empty".to_owned(),
            ));
        }
        let model = setting::ActiveModel {
            key: Set(trimmed_key.to_owned()),
            value: Set(value.to_owned()),
        };
        setting::Entity::insert(model)
            .on_conflict(
                OnConflict::column(setting::Column::Key)
                    .update_column(setting::Column::Value)
                    .to_owned(),
            )
            .exec(&self.conn)
            .await?;
        Ok(())
    }

    /// Deletes an application setting by key, returning `true` if a row was removed.
    pub async fn delete_setting(&self, key: &str) -> Result<bool, DbError> {
        let trimmed_key = key.trim();
        if trimmed_key.is_empty() {
            return Ok(false);
        }
        let res = setting::Entity::delete_by_id(trimmed_key.to_owned())
            .exec(&self.conn)
            .await?;
        Ok(res.rows_affected > 0)
    }

    /// Returns high-level database status metrics via `SeaORM` count queries.
    pub async fn status(&self) -> Result<LibraryStatus, DbError> {
        let item_count = item::Entity::find()
            .filter(item::Column::Archived.eq(0))
            .count(&self.conn)
            .await?;
        Ok(LibraryStatus {
            database_path: self.path.to_string_lossy().into_owned(),
            fts5_enabled: self.fts5_enabled,
            schema_version: CURRENT_SCHEMA_VERSION,
            search_indexing: false,
            item_count,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm::ActiveModelTrait;
    use tempfile::tempdir;

    #[tokio::test]
    async fn migrates_persistent_sqlite_database_and_upserts_settings() {
        let dir = tempdir().expect("tempdir");
        let db = LibraryDb::open(dir.path().join("library.sqlite"))
            .await
            .expect("open");

        let status = db.status().await.expect("status");
        assert!(status.fts5_enabled);
        assert_eq!(status.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(status.item_count, 0);

        db.set_setting("onboarding_completed", "1")
            .await
            .expect("set");
        assert_eq!(
            db.get_setting("onboarding_completed")
                .await
                .expect("get")
                .as_deref(),
            Some("1")
        );
        db.set_setting("onboarding_completed", "2")
            .await
            .expect("update");
        assert_eq!(
            db.get_setting("onboarding_completed")
                .await
                .expect("get updated")
                .as_deref(),
            Some("2")
        );
    }

    #[tokio::test]
    async fn enforces_foreign_keys_and_busy_timeout_on_every_pooled_connection() {
        let dir = tempdir().expect("tempdir");
        let db = LibraryDb::open(dir.path().join("pooled.sqlite"))
            .await
            .expect("open");

        // Fan out concurrent queries to exercise multiple connections in the pool.
        let mut handles = Vec::new();
        for _ in 0..8 {
            let db_clone = db.clone();
            handles.push(tokio::spawn(async move {
                let fk_row = db_clone
                    .conn()
                    .query_one_raw(Statement::from_string(
                        DbBackend::Sqlite,
                        "PRAGMA foreign_keys;".to_owned(),
                    ))
                    .await
                    .expect("fk pragma")
                    .expect("fk row");
                let fk_enabled: i64 = fk_row.try_get_by_index(0).expect("fk col");
                assert_eq!(fk_enabled, 1);

                let busy_row = db_clone
                    .conn()
                    .query_one_raw(Statement::from_string(
                        DbBackend::Sqlite,
                        "PRAGMA busy_timeout;".to_owned(),
                    ))
                    .await
                    .expect("busy pragma")
                    .expect("busy row");
                let busy_ms: i64 = busy_row.try_get_by_index(0).expect("busy col");
                assert_eq!(busy_ms, 5_000);
            }));
        }
        for handle in handles {
            handle.await.expect("join");
        }

        // Foreign key violation referencing a nonexistent item must be rejected.
        let fk_err = db.upsert_item_color("missing-item", "blue", 0.5).await;
        assert!(fk_err.is_err());
    }

    #[tokio::test]
    async fn entity_insert_updates_fts5_and_status_count() {
        let db = LibraryDb::open_in_memory().await.expect("open");
        item::ActiveModel {
            id: Set("it_1".to_owned()),
            kind: Set("Note".to_owned()),
            title: Set(Some("`SeaORM` Engine".to_owned())),
            description: Set(None),
            body: Set("Typed migrations and ORM access".to_owned()),
            body_format: Set("md".to_owned()),
            note: Set(String::new()),
            source_url: Set(None),
            source_label: Set(None),
            local_asset_path: Set(None),
            thumbnail_path: Set(None),
            ocr_text: Set(String::new()),
            metadata: Set("{}".to_owned()),
            created_at: Set(100),
            updated_at: Set(100),
            archived: Set(0),
            favorite: Set(0),
        }
        .insert(db.conn())
        .await
        .expect("insert item");

        assert_eq!(db.status().await.expect("status").item_count, 1);
    }

    #[tokio::test]
    async fn overwrites_and_deletes_app_settings_keys_cleanly() {
        let db = LibraryDb::open_in_memory().await.expect("open");

        assert!(matches!(
            db.set_setting("   ", "val").await,
            Err(DbError::InvalidArgument(_))
        ));

        db.set_setting("theme", "light").await.expect("set initial");
        assert_eq!(
            db.get_setting("theme").await.expect("get").as_deref(),
            Some("light")
        );

        // Overwrite with a new value and with an empty value.
        db.set_setting("theme", "dark").await.expect("overwrite 1");
        assert_eq!(
            db.get_setting("theme").await.expect("get dark").as_deref(),
            Some("dark")
        );
        db.set_setting("theme", "").await.expect("overwrite empty");
        assert_eq!(
            db.get_setting("theme").await.expect("get empty").as_deref(),
            Some("")
        );

        // Deleting returns true once, then false idempotently.
        assert!(db.delete_setting("theme").await.expect("delete existing"));
        assert_eq!(db.get_setting("theme").await.expect("after delete"), None);
        assert!(!db.delete_setting("theme").await.expect("delete again"));
        assert!(!db.delete_setting("   ").await.expect("delete blank"));

        // Re-inserting after delete works cleanly.
        db.set_setting("theme", "system").await.expect("re-insert");
        assert_eq!(
            db.get_setting("theme")
                .await
                .expect("get re-inserted")
                .as_deref(),
            Some("system")
        );
    }

    #[tokio::test]
    async fn perf_indexes_migration_creates_and_rolls_back_covering_indexes() {
        const EXPECTED_INDEXES: [&str; 6] = [
            "idx_items_source_url",
            "idx_items_archived_kind",
            "idx_space_items_item",
            "idx_space_exclusions_item",
            "idx_jobs_status_lease",
            "idx_item_embeddings_kind_model",
        ];

        let db = LibraryDb::open_in_memory().await.expect("open");
        let rows = db
            .conn()
            .query_all_raw(Statement::from_string(
                DbBackend::Sqlite,
                "SELECT name FROM sqlite_master WHERE type = 'index';".to_owned(),
            ))
            .await
            .expect("query sqlite_master");
        let names: Vec<String> = rows
            .into_iter()
            .filter_map(|r| r.try_get_by_index::<String>(0).ok())
            .collect();
        for expected in EXPECTED_INDEXES {
            assert!(
                names.iter().any(|n| n == expected),
                "missing index {expected}"
            );
        }

        // Verify rollback and re-application succeed cleanly.
        Migrator::down(db.conn(), Some(1))
            .await
            .expect("rollback perf indexes");
        Migrator::up(db.conn(), None)
            .await
            .expect("reapply perf indexes");
    }

    #[tokio::test]
    async fn applies_performance_pragmas_on_persistent_pool_connections() {
        let dir = tempdir().expect("tempdir");
        let db = LibraryDb::open(dir.path().join("pragmas.sqlite"))
            .await
            .expect("open");

        let temp_store: i64 = db
            .conn()
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "PRAGMA temp_store;".to_owned(),
            ))
            .await
            .expect("temp_store")
            .expect("row")
            .try_get_by_index(0)
            .expect("col");
        assert_eq!(temp_store, 2, "temp_store=MEMORY must report 2");

        let cache_size: i64 = db
            .conn()
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "PRAGMA cache_size;".to_owned(),
            ))
            .await
            .expect("cache_size")
            .expect("row")
            .try_get_by_index(0)
            .expect("col");
        assert_eq!(cache_size, -64_000);

        let journal_limit: i64 = db
            .conn()
            .query_one_raw(Statement::from_string(
                DbBackend::Sqlite,
                "PRAGMA journal_size_limit;".to_owned(),
            ))
            .await
            .expect("journal_size_limit")
            .expect("row")
            .try_get_by_index(0)
            .expect("col");
        assert_eq!(journal_limit, 67_108_864);
    }
}
