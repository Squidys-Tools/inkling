//! The full-text index over items.
//!
//! It is derived from `items`, so it is brought up to date when the library opens rather
//! than by a migration: a schema migration would stop an earlier version of the app from
//! opening the library again.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement, TransactionTrait};

/// The words in `row`'s metadata that search matches: what the person wrote or saved,
/// never keys, markup or bookkeeping. An imported link's tags, folder and note from the
/// other app are the person's words.
fn words(row: &str) -> String {
    format!(
        "CASE WHEN json_valid({row}.metadata) THEN (
            SELECT group_concat(atom, ' ') FROM json_tree({row}.metadata)
            WHERE fullkey IN ('$.text', '$.quoteText', '$.attribution', '$.author',
                    '$.publishedDate', '$.fileName', '$.social.authorName',
                    '$.social.authorHandle', '$.social.text', '$.imported.note')
                OR (fullkey = '$.extractedText'
                    AND atom IS NOT json_extract({row}.metadata, '$.text'))
                OR ((fullkey LIKE '$.imported.tags[%' OR fullkey LIKE '$.imported.folder[%')
                    AND type = 'text')
        ) END"
    )
}

/// Rebuilds an index that does not yet cover the metadata words.
pub(crate) async fn ensure(conn: &DatabaseConnection) -> Result<(), DbErr> {
    let current = conn
        .query_one_raw(Statement::from_string(
            DbBackend::Sqlite,
            "SELECT 1 FROM pragma_table_info('items_fts') WHERE name = 'extra';",
        ))
        .await?
        .is_some();
    if current {
        return Ok(());
    }
    let columns = "rowid, title, description, body, note, ocr_text, source_label, extra";
    let values = |row: &str| {
        format!(
            "{row}.rowid, {row}.title, {row}.description, {row}.body, {row}.note,
             {row}.ocr_text, {row}.source_label, {}",
            words(row)
        )
    };
    let (new, stored) = (values("new"), values("items"));
    let add = format!("INSERT INTO items_fts({columns}) VALUES ({new});");
    let remove = "DELETE FROM items_fts WHERE rowid = old.rowid;";
    let txn = conn.begin().await?;
    // The index keeps no copy of the words: search only asks it which rows match.
    txn.execute_unprepared(&format!(
        "DROP TRIGGER IF EXISTS items_au;
        DROP TRIGGER IF EXISTS items_ad;
        DROP TRIGGER IF EXISTS items_ai;
        DROP TABLE IF EXISTS items_fts;
        CREATE VIRTUAL TABLE items_fts USING fts5(
            title, description, body, note, ocr_text, source_label, extra,
            content='',
            contentless_delete=1,
            tokenize='unicode61 remove_diacritics 2'
        );
        CREATE TRIGGER items_ai AFTER INSERT ON items BEGIN {add} END;
        CREATE TRIGGER items_ad AFTER DELETE ON items BEGIN {remove} END;
        CREATE TRIGGER items_au AFTER UPDATE ON items BEGIN {remove} {add} END;
        INSERT INTO items_fts({columns}) SELECT {stored} FROM items;"
    ))
    .await?;
    txn.commit().await
}
