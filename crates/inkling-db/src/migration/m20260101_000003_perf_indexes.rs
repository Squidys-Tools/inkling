use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub(super) struct Migration;

const INDEX_STATEMENTS: [&str; 6] = [
    "CREATE INDEX IF NOT EXISTS idx_items_source_url ON items (source_url, archived, created_at);",
    "CREATE INDEX IF NOT EXISTS idx_items_archived_kind ON items (archived, kind);",
    "CREATE INDEX IF NOT EXISTS idx_space_items_item ON space_items (item_id, space_id);",
    "CREATE INDEX IF NOT EXISTS idx_space_exclusions_item ON space_exclusions (item_id, space_id);",
    "CREATE INDEX IF NOT EXISTS idx_jobs_status_lease ON jobs (status, lease_until);",
    "CREATE INDEX IF NOT EXISTS idx_item_embeddings_kind_model ON item_embeddings (kind, model);",
];

const DROP_STATEMENTS: [&str; 6] = [
    "DROP INDEX IF EXISTS idx_item_embeddings_kind_model;",
    "DROP INDEX IF EXISTS idx_jobs_status_lease;",
    "DROP INDEX IF EXISTS idx_space_exclusions_item;",
    "DROP INDEX IF EXISTS idx_space_items_item;",
    "DROP INDEX IF EXISTS idx_items_archived_kind;",
    "DROP INDEX IF EXISTS idx_items_source_url;",
];

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        for sql in INDEX_STATEMENTS {
            db.execute_unprepared(sql).await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        for sql in DROP_STATEMENTS {
            db.execute_unprepared(sql).await?;
        }
        Ok(())
    }
}
