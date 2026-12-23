//! Opening the library's SQLite file. This port reads the schema the app already made; it
//! does not migrate, and it saves a copy of the database before it may ever write to it.

use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// `SCHEMA_VERSION` in `packages/library/src/storage/schema-version.ts`.
const SCHEMA_VERSION: i64 = 15;

pub struct Library {
    pub connection: Connection,
    pub database_path: PathBuf,
}

/// Saves the database as it was before this port first opened it, once. `VACUUM INTO` reads
/// through the write-ahead log, which a copy of the file alone would miss.
fn back_up(source: &Connection, library_directory: &Path) -> Result<(), String> {
    let folder = library_directory.join("backups");
    let backup = folder.join("before-rust.sqlite3");
    if backup.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    // Under another name until it is whole, so half a copy never passes for the backup.
    let partial = folder.join("before-rust.sqlite3.partial");
    let _ = std::fs::remove_file(&partial);
    let target = partial
        .to_str()
        .ok_or("the library's path is not valid Unicode")?;
    source
        .execute("VACUUM INTO ?1", [target])
        .map_err(|error| error.to_string())?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(&partial)
        .and_then(|file| file.sync_all())
        .map_err(|error| error.to_string())?;
    std::fs::rename(&partial, &backup).map_err(|error| error.to_string())
}

pub fn open(library_directory: &Path) -> Result<Library, String> {
    let database_path = library_directory.join("library.sqlite3");
    let failed = |error: rusqlite::Error| format!("the library could not be opened: {error}");
    let reader = Connection::open_with_flags(&database_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(failed)?;
    reader
        .busy_timeout(Duration::from_secs(5))
        .map_err(failed)?;
    let version: i64 = reader
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(failed)?;
    if version != SCHEMA_VERSION {
        return Err(format!(
            "the library has schema {version} and this service reads schema {SCHEMA_VERSION}; it is unchanged"
        ));
    }
    back_up(&reader, library_directory)
        .map_err(|error| format!("the library could not be backed up first: {error}"))?;
    drop(reader);
    let connection = Connection::open_with_flags(&database_path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(failed)?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(failed)?;
    Ok(Library {
        connection,
        database_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("inkling-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn library(folder: &Path, version: i64) -> Connection {
        let connection = Connection::open(folder.join("library.sqlite3")).unwrap();
        connection
            .execute_batch(&format!(
                "PRAGMA journal_mode = WAL; CREATE TABLE kept (word TEXT);
                 INSERT INTO kept VALUES ('first'); PRAGMA user_version = {version};"
            ))
            .unwrap();
        connection
    }

    fn words(path: PathBuf) -> Vec<String> {
        let connection = Connection::open(path).unwrap();
        let mut statement = connection.prepare("SELECT word FROM kept").unwrap();
        let rows = statement.query_map([], |row| row.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    }

    #[test]
    fn the_first_open_saves_what_the_write_ahead_log_holds_and_later_ones_keep_that_copy() {
        let folder = folder("backup");
        // Still open, so the row is in the log and not yet in the file.
        let writer = library(&folder, SCHEMA_VERSION);
        let opened = open(&folder).unwrap();
        writer
            .execute("INSERT INTO kept VALUES ('later')", [])
            .unwrap();
        drop(opened);
        open(&folder).unwrap();
        assert_eq!(
            words(folder.join("backups/before-rust.sqlite3")),
            vec!["first"]
        );
        // Windows won't delete a file that is still open.
        drop(writer);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_library_that_cannot_be_backed_up_is_not_opened_for_writing() {
        let folder = folder("no-backup");
        drop(library(&folder, SCHEMA_VERSION));
        // A file where the backups folder goes.
        std::fs::write(folder.join("backups"), "").unwrap();
        let refused = open(&folder).err().unwrap();
        assert!(refused.contains("backed up"), "{refused}");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn another_schema_is_left_alone() {
        let folder = folder("schema");
        drop(library(&folder, SCHEMA_VERSION + 1));
        assert!(open(&folder).is_err());
        assert!(!folder.join("backups").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
