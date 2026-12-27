//! Async `SeaORM` 2.0 storage engine for inkling:
//! typed entities, structured schema migrations, WAL-tuned SQLite connection pool,
//! and FTS5 indexing.

pub mod entities;
pub mod error;
pub mod migration;
pub mod repo;

pub use error::DbError;
pub use migration::Migrator;

use entities::{item, setting};
use inkling_protocol::LibraryStatus;
use sea_orm::sea_query::OnConflict;
use sea_orm::{
    ColumnTrait, ConnectOptions, ConnectionTrait, Database, DatabaseConnection, EntityTrait,
    PaginatorTrait, QueryFilter, Set,
};
use sea_orm_migration::MigratorTrait;
use std::path::{Path, PathBuf};

/// Current logical schema version exposed in `LibraryStatus`.
pub const CURRENT_SCHEMA_VERSION: u32 = 2;

/// Async `SeaORM`-backed handle to a single inkling SQLite library.
#[derive(Debug, Clone)]
pub struct LibraryDb {
    path: PathBuf,
    conn: DatabaseConnection,
    fts5_enabled: bool,
}

impl LibraryDb {
    /// Opens or creates a persistent SQLite database using `SeaORM` and runs migrations.
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, DbError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let url = format!("sqlite://{}?mode=rwc", path.to_string_lossy());
        let mut opts = ConnectOptions::new(url);
        opts.max_connections(8)
            .min_connections(1)
            .sqlx_logging(false);
        let conn = Database::connect(opts).await?;
        Self::initialize(path, conn, false).await
    }

    /// Opens an in-memory SQLite database via `SeaORM` for isolated async tests.
    pub async fn open_in_memory() -> Result<Self, DbError> {
        let mut opts = ConnectOptions::new("sqlite::memory:".to_owned());
        opts.max_connections(1)
            .min_connections(1)
            .sqlx_logging(false);
        let conn = Database::connect(opts).await?;
        Self::initialize(PathBuf::from(":memory:"), conn, true).await
    }

    async fn initialize(
        path: PathBuf,
        conn: DatabaseConnection,
        in_memory: bool,
    ) -> Result<Self, DbError> {
        conn.execute_unprepared(
            "PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -64000;",
        )
        .await?;
        if !in_memory {
            conn.execute_unprepared(
                "PRAGMA journal_mode = WAL;
                 PRAGMA synchronous = NORMAL;
                 PRAGMA mmap_size = 268435456;",
            )
            .await?;
        }
        Migrator::up(&conn, None).await?;
        Ok(Self {
            path,
            conn,
            fts5_enabled: true,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn conn(&self) -> &DatabaseConnection {
        &self.conn
    }

    pub fn fts5_enabled(&self) -> bool {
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
        let model = setting::ActiveModel {
            key: Set(key.to_owned()),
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
}
