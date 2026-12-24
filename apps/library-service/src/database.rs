//! Opening the library's SQLite file, and telling the windows what changed in it. This port
//! works on the schema the app already made; it does not migrate.

use crate::meaning::Memory;
use crate::worker::Worker;
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::Notify;

/// `SCHEMA_VERSION` in `packages/library/src/storage/schema-version.ts`.
const SCHEMA_VERSION: i64 = 15;

/// An open `changes` stream: the connection it goes out on, and the request it answers.
struct Subscriber {
    sender: UnboundedSender<Value>,
    request: Value,
}

/// A Space taken out of the library, kept in memory for an undo. Its row and what it held are
/// JSON that SQLite wrote and reads back.
pub struct DeletedSpace {
    pub id: String,
    pub row: String,
    pub members: String,
    pub excluded: String,
}

pub struct Library {
    pub connection: Connection,
    pub database_path: PathBuf,
    /// The newest few, oldest first.
    pub deleted_spaces: RefCell<Vec<DeletedSpace>>,
    subscribers: RefCell<Vec<Subscriber>>,
    pub worker: Worker,
    pub memory: Memory,
    /// The queue changed, so an idle lane may have something to do.
    pub queued: Notify,
    /// The first lane found nothing left to do, having seen this revision of the queue.
    pub scanned: Cell<Option<i64>>,
    pub settled: Notify,
    /// A PDF was read and still has no card image, so the backfill looks again.
    pub missing_pdf_page: Cell<bool>,
}

impl Library {
    pub fn assets(&self) -> PathBuf {
        self.database_path.with_file_name("assets")
    }

    pub fn subscribe(&self, sender: &UnboundedSender<Value>, request: Value) {
        self.subscribers.borrow_mut().push(Subscriber {
            sender: sender.clone(),
            request,
        });
    }

    pub fn unsubscribe(&self, sender: &UnboundedSender<Value>, request: &Value) {
        self.subscribers
            .borrow_mut()
            .retain(|one| !(one.sender.same_channel(sender) && one.request == *request));
    }

    pub fn unsubscribe_all(&self, sender: &UnboundedSender<Value>) {
        self.subscribers
            .borrow_mut()
            .retain(|one| !one.sender.same_channel(sender));
    }

    /// Sends a `LibraryChange` to every window listening. Only for what has been committed.
    pub fn publish(&self, change: Value) {
        for one in self.subscribers.borrow().iter() {
            let _ = one.sender.send(json!({
                "_tag": "Chunk",
                "requestId": one.request,
                "values": [change],
            }));
        }
    }
}

pub fn open(library_directory: &Path) -> Result<Library, String> {
    let database_path = library_directory.join("library.sqlite3");
    let failed = |error: rusqlite::Error| format!("the library could not be opened: {error}");
    // Read-only until the schema is known to be one this port may write to.
    let connect = |flags| {
        let connection = Connection::open_with_flags(&database_path, flags).map_err(failed)?;
        connection
            .busy_timeout(Duration::from_secs(5))
            .map_err(failed)?;
        Ok::<_, String>(connection)
    };
    let version: i64 = connect(OpenFlags::SQLITE_OPEN_READ_ONLY)?
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(failed)?;
    if version != SCHEMA_VERSION {
        return Err(format!(
            "the library has schema {version} and this service knows schema {SCHEMA_VERSION}; it is unchanged"
        ));
    }
    let connection = connect(OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    // Reading the library elsewhere, as an export does, never holds up a save.
    connection
        .pragma_update(None, "journal_mode", "WAL")
        .map_err(failed)?;
    // Deleting an item takes its jobs and search data with it.
    connection
        .pragma_update(None, "foreign_keys", true)
        .map_err(failed)?;
    Ok(Library {
        connection,
        database_path,
        deleted_spaces: RefCell::default(),
        subscribers: RefCell::default(),
        worker: Worker::default(),
        memory: Memory::default(),
        queued: Notify::new(),
        scanned: Cell::default(),
        settled: Notify::new(),
        missing_pdf_page: Cell::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_schema_is_refused_and_left_alone() {
        let folder = std::env::temp_dir().join(format!("inkling-schema-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("library.sqlite3");
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(open(&folder).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
