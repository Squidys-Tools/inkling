use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub(super) struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared(
            "CREATE VIRTUAL TABLE IF NOT EXISTS items_fts USING fts5(
                title,
                description,
                body,
                note,
                ocr_text,
                source_label,
                content='items',
                content_rowid='rowid',
                tokenize='unicode61 remove_diacritics 2'
            );
            CREATE TRIGGER IF NOT EXISTS items_ai AFTER INSERT ON items BEGIN
                INSERT INTO items_fts(rowid, title, description, body, note, ocr_text, source_label)
                VALUES (new.rowid, new.title, new.description, new.body, new.note, new.ocr_text, new.source_label);
            END;
            CREATE TRIGGER IF NOT EXISTS items_ad AFTER DELETE ON items BEGIN
                INSERT INTO items_fts(items_fts, rowid, title, description, body, note, ocr_text, source_label)
                VALUES ('delete', old.rowid, old.title, old.description, old.body, old.note, old.ocr_text, old.source_label);
            END;
            CREATE TRIGGER IF NOT EXISTS items_au AFTER UPDATE ON items BEGIN
                INSERT INTO items_fts(items_fts, rowid, title, description, body, note, ocr_text, source_label)
                VALUES ('delete', old.rowid, old.title, old.description, old.body, old.note, old.ocr_text, old.source_label);
                INSERT INTO items_fts(rowid, title, description, body, note, ocr_text, source_label)
                VALUES (new.rowid, new.title, new.description, new.body, new.note, new.ocr_text, new.source_label);
            END;",
        )
        .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        db.execute_unprepared(
            "DROP TRIGGER IF EXISTS items_au;
             DROP TRIGGER IF EXISTS items_ad;
             DROP TRIGGER IF EXISTS items_ai;
             DROP TABLE IF EXISTS items_fts;",
        )
        .await?;
        Ok(())
    }
}
