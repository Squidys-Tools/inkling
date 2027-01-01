//! A library in counts, for finding out what is wrong with it. Nothing a person saved is
//! read, and the database is opened without migrating or writing to it.

use crate::{DbError, Migrator, open_read_only};
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use sea_orm_migration::MigratorTrait;
use std::path::Path;

/// What can be counted in a library's database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryCheck {
    /// The migrations the database has had, and the ones this build knows.
    pub migrations: (i64, usize),
    /// What SQLite's quick check says, `ok` when nothing is wrong.
    pub integrity: String,
    pub items_by_kind: Vec<(String, i64)>,
    /// Items in the Trash, which the counts by kind include.
    pub trashed: i64,
    pub jobs_by_status: Vec<(String, i64)>,
    /// Failed jobs by kind, most common first. Their messages are left out, as they can
    /// name what was saved.
    pub failed_jobs: Vec<(String, i64)>,
}

/// Counts what is in the database at `path`.
pub async fn check_library(path: &Path) -> Result<LibraryCheck, DbError> {
    let conn = open_read_only(path).await?;
    let check = LibraryCheck {
        migrations: (
            count(&conn, "SELECT COUNT(*) FROM seaql_migrations").await?,
            Migrator::migrations().len(),
        ),
        integrity: first_line(&conn, "PRAGMA quick_check").await?,
        items_by_kind: counts(&conn, "SELECT kind, COUNT(*) FROM items GROUP BY kind").await?,
        trashed: count(&conn, "SELECT COUNT(*) FROM items WHERE archived <> 0").await?,
        jobs_by_status: counts(&conn, "SELECT status, COUNT(*) FROM jobs GROUP BY status").await?,
        failed_jobs: counts(
            &conn,
            "SELECT kind, COUNT(*) FROM jobs WHERE status = 'failed' GROUP BY kind \
             ORDER BY COUNT(*) DESC, kind",
        )
        .await?,
    };
    conn.close().await?;
    Ok(check)
}

fn statement(sql: &str) -> Statement {
    Statement::from_string(DbBackend::Sqlite, sql)
}

async fn count(conn: &DatabaseConnection, sql: &str) -> Result<i64, DbError> {
    let row = conn.query_one_raw(statement(sql)).await?;
    Ok(match row {
        Some(row) => row.try_get_by_index(0)?,
        None => 0,
    })
}

async fn first_line(conn: &DatabaseConnection, sql: &str) -> Result<String, DbError> {
    let row = conn.query_one_raw(statement(sql)).await?;
    Ok(match row {
        Some(row) => row.try_get_by_index(0)?,
        None => String::new(),
    })
}

async fn counts(conn: &DatabaseConnection, sql: &str) -> Result<Vec<(String, i64)>, DbError> {
    let rows = conn.query_all_raw(statement(sql)).await?;
    rows.into_iter()
        .map(|row| Ok((row.try_get_by_index(0)?, row.try_get_by_index(1)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LibraryDb;
    use inkling_protocol::rpc::CreateNoteInput;

    #[tokio::test]
    async fn a_library_is_counted_without_reading_what_is_in_it() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("library.sqlite3");
        let db = LibraryDb::open(&path).await.expect("database");
        db.create_note(CreateNoteInput {
            title: Some("Heron".to_owned()),
            body: "at the reservoir".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("note");

        let check = check_library(&path).await.expect("check");
        assert_eq!(check.integrity, "ok");
        assert_eq!(check.items_by_kind, [("Note".to_owned(), 1)]);
        assert_eq!(check.trashed, 0);
        let (had, known) = check.migrations;
        assert_eq!(usize::try_from(had), Ok(known));
        assert!(!format!("{check:?}").contains("Heron"));
    }

    #[tokio::test]
    async fn a_file_that_is_not_a_library_says_so() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("library.sqlite3");
        std::fs::write(&path, "not a database, however long it is made to look").expect("write");
        assert!(check_library(&path).await.is_err());
    }
}
