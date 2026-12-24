//! Opening the library's SQLite file. This port reads the schema the app already made, and
//! opens it read-only: nothing here writes yet.

use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// `SCHEMA_VERSION` in `packages/library/src/storage/schema-version.ts`.
const SCHEMA_VERSION: i64 = 15;

pub struct Library {
    pub connection: Connection,
    pub database_path: PathBuf,
}

pub fn open(library_directory: &Path) -> Result<Library, String> {
    let database_path = library_directory.join("library.sqlite3");
    let failed = |error: rusqlite::Error| format!("the library could not be opened: {error}");
    let connection = Connection::open_with_flags(&database_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(failed)?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(failed)?;
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(failed)?;
    if version != SCHEMA_VERSION {
        return Err(format!(
            "the library has schema {version} and this service reads schema {SCHEMA_VERSION}; it is unchanged"
        ));
    }
    Ok(Library {
        connection,
        database_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(name: &str, version: i64) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("inkling-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Connection::open(folder.join("library.sqlite3"))
            .unwrap()
            .execute_batch(&format!(
                "PRAGMA journal_mode = WAL; CREATE TABLE kept (word TEXT);
                 PRAGMA user_version = {version};"
            ))
            .unwrap();
        folder
    }

    #[test]
    fn a_library_is_opened_without_the_means_to_change_it() {
        let folder = library("read-only", SCHEMA_VERSION);
        let opened = open(&folder).unwrap();
        assert!(opened
            .connection
            .execute("INSERT INTO kept VALUES ('x')", [])
            .is_err());
        drop(opened);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn another_schema_is_refused() {
        let folder = library("schema", SCHEMA_VERSION + 1);
        assert!(open(&folder).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
