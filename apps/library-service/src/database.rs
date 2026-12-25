//! Opening the library's SQLite file, and telling the windows what changed in it.

use crate::agent::Access;
use crate::app::App;
use crate::download::Web;
use crate::inbox::Inbox;
use crate::meaning::Memory;
use crate::models::{Models, Places};
use crate::receiver::Receiver;
use crate::schema;
use crate::screenshots::Screenshots;
use crate::web;
use crate::worker::Worker;
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::Notify;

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

/// What this service knows of the app that started it.
#[derive(Clone, Default)]
pub struct Programs {
    pub app_version: String,
    /// The built page a browser gets.
    pub renderer_directory: Option<PathBuf>,
    /// The script that reads saved pages. Without it, the worker reads them.
    pub page_reader: Option<PathBuf>,
    pub models: Places,
    /// The model, compressed, that text in pictures is read with. Without it, the worker reads it.
    pub text_model: Option<PathBuf>,
    /// Where screenshots usually go. Without it, nothing is taken in from outside the app.
    pub pictures_directory: Option<PathBuf>,
    /// The contract tests' own server, asked instead of the web.
    pub web_stand_in: Option<String>,
}

pub struct Library {
    pub connection: Connection,
    pub database_path: PathBuf,
    pub programs: Programs,
    /// Bytes on disk, once counted.
    pub size: Cell<Option<u64>>,
    /// The newest few, oldest first.
    pub deleted_spaces: RefCell<Vec<DeletedSpace>>,
    subscribers: RefCell<Vec<Subscriber>>,
    pub worker: Worker,
    pub models: Models,
    pub web: web::Host,
    pub internet: Web,
    pub app: Rc<App>,
    pub agents: Access,
    pub inbox: Inbox,
    pub receiver: Receiver,
    pub screenshots: Screenshots,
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

pub fn open(
    library_directory: &Path,
    mut programs: Programs,
    app: Rc<App>,
) -> Result<Library, String> {
    let database_path = library_directory.join("library.sqlite3");
    let failed = |error: rusqlite::Error| format!("the library could not be opened: {error}");
    if database_path.exists() {
        // Read-only, so a newer library is not even touched.
        let connection =
            Connection::open_with_flags(&database_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(failed)?;
        schema::version(&connection)?;
    }
    let mut connection = Connection::open(&database_path).map_err(failed)?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(failed)?;
    schema::prepare(&mut connection)?;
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
        size: Cell::default(),
        deleted_spaces: RefCell::default(),
        subscribers: RefCell::default(),
        worker: Worker::default(),
        models: Models::new(std::mem::take(&mut programs.models)),
        web: web::Host::new(library_directory, programs.renderer_directory.clone()),
        internet: Web::new(programs.web_stand_in.clone()),
        app,
        agents: Access::new(library_directory),
        inbox: Inbox::default(),
        receiver: Receiver::new(library_directory),
        screenshots: Screenshots::new(
            library_directory,
            programs
                .pictures_directory
                .as_deref()
                .unwrap_or(library_directory),
        ),
        memory: Memory::default(),
        queued: Notify::new(),
        scanned: Cell::default(),
        settled: Notify::new(),
        missing_pdf_page: Cell::default(),
        programs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Helpers;

    #[test]
    fn another_schema_is_refused_and_left_alone() {
        let folder = std::env::temp_dir().join(format!("inkling-schema-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("library.sqlite3");
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", schema::VERSION + 1)
            .unwrap();
        let before = std::fs::read(&path).unwrap();
        assert!(open(&folder, Programs::default(), App::new(Helpers::default())).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
