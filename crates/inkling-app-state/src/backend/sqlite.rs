//! Async SQLite persistence sink and snapshot loader for [`crate::state::InklingApp`].

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_protocol::rpc::{
    CaptureUrlInput, CreateNoteInput, CreateQuoteInput, CreateSpaceInput, UpdateItemInput,
    UpdateSpaceInput,
};
use inkling_protocol::{CardScope, LibraryCard, Space, SpaceColor, SpaceKind, SpaceQuery};
use inkling_rune_kit::InklingThemeMode;

use crate::state::{LibraryStore, UpdateChannel};

/// Async persistence bridge invoked by [`crate::state::InklingApp`] mutations.
pub trait PersistenceSink: Send + Sync {
    fn save_setting(&self, key: &str, value: &str);
    fn create_note(&self, card: &LibraryCard, body: &str);
    fn create_quote(&self, card: &LibraryCard, body: &str);
    fn capture_url(&self, card: &LibraryCard);
    fn update_item(&self, id: &str, title: Option<String>, body: String, note: String);
    fn set_archived(&self, id: &str, archived: bool);
    fn delete_item(&self, id: &str);
    fn empty_trash(&self);
    fn remove_samples(&self);
    fn create_space(&self, space: &Space);
    fn update_space(&self, id: &str, name: Option<String>, color: Option<SpaceColor>);
    fn update_space_query(&self, id: &str, query: &SpaceQuery);
    fn delete_space(&self, id: &str);
    fn swap_spaces(&self, a: &str, b: &str);
    fn set_space_membership(&self, space_id: &str, item_id: &str, member: bool);

    /// Writes a backup into a new folder inside `destination` and returns a status summary.
    fn export_backup(&self, _destination: &Path) -> Result<String, String> {
        Err("Backup export requires a connected local library.".to_owned())
    }

    /// When the last backup was made and what it held, in words.
    fn last_backup(&self) -> Option<String> {
        None
    }

    /// Restores the backup in `folder`, and returns a status summary with the library
    /// as it then is.
    fn restore_backup(&self, _folder: &Path) -> Result<(String, LibraryStore), String> {
        Err("Restore requires a connected local library.".to_owned())
    }

    /// Runs an asynchronous or blocking software update check for `channel`.
    fn check_updates(&self, _channel: UpdateChannel) -> Option<String> {
        None
    }
}

/// Loads the persisted appearance theme from `appearance.theme` if set in SQLite.
pub async fn load_saved_theme(db: &LibraryDb) -> Option<InklingThemeMode> {
    let raw = db.get_setting("appearance.theme").await.ok()??;
    InklingThemeMode::ALL
        .into_iter()
        .find(|mode| mode.label().eq_ignore_ascii_case(raw.trim()))
}

/// Live `inkling-db` persistence sink dispatching writes onto a background Tokio runtime.
#[derive(Debug, Clone)]
pub struct SqlitePersistenceSink {
    db: LibraryDb,
    handle: tokio::runtime::Handle,
}

impl SqlitePersistenceSink {
    /// Creates a new sink bound to an already-opened [`LibraryDb`] and Tokio runtime handle.
    #[must_use]
    pub fn new(db: LibraryDb, handle: tokio::runtime::Handle) -> Self {
        Self { db, handle }
    }

    /// Opens a library directory on disk, runs migrations, and loads a complete [`LibraryStore`] snapshot.
    pub async fn load_library_store(dir: &Path) -> Result<(LibraryDb, LibraryStore), String> {
        let paths = LibraryPaths::new(dir);
        paths.ensure_dirs().map_err(|e| e.to_string())?;
        let db = LibraryDb::open(paths.database())
            .await
            .map_err(|e| e.to_string())?;
        let store = snapshot_from_db(&db).await?;
        Ok((db, store))
    }
}

/// Every card in `scope`. One query answers a page at most, and this app searches and
/// shows only what it has loaded.
async fn all_cards(db: &LibraryDb, scope: &CardScope) -> Result<Vec<LibraryCard>, String> {
    let mut cards = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = db
            .list_cards(scope, cursor.as_deref(), u32::MAX)
            .await
            .map_err(|e| e.to_string())?;
        cards.extend(page.cards);
        cursor = page.next;
        if cursor.is_none() {
            return Ok(cards);
        }
    }
}

/// Reads all active cards, archived cards, spaces, bodies, and memberships from [`LibraryDb`].
pub async fn snapshot_from_db(db: &LibraryDb) -> Result<LibraryStore, String> {
    let mut cards = all_cards(db, &CardScope::Active {}).await?;
    cards.extend(all_cards(db, &CardScope::Archived {}).await?);
    let spaces = db.list_spaces().await.map_err(|e| e.to_string())?;

    let mut bodies = HashMap::new();
    let mut notes = HashMap::new();
    for card in &cards {
        if let Ok(Some(record)) = db.get_item(&card.id).await {
            if !record.detail.body.is_empty() {
                bodies.insert(card.id.clone(), record.detail.body);
            }
            if !record.detail.note.is_empty() {
                notes.insert(card.id.clone(), record.detail.note);
            }
        }
    }

    let mut space_members: HashMap<String, HashSet<String>> = HashMap::new();
    for space in &spaces {
        if space.kind == SpaceKind::Regular {
            let scope = CardScope::Space {
                space_id: space.id.clone(),
            };
            let set = all_cards(db, &scope)
                .await?
                .into_iter()
                .map(|c| c.id)
                .collect();
            space_members.insert(space.id.clone(), set);
        }
    }

    Ok(LibraryStore {
        cards,
        bodies,
        notes,
        articles: HashMap::new(),
        spaces,
        space_members,
        ..LibraryStore::default()
    })
}

impl PersistenceSink for SqlitePersistenceSink {
    fn save_setting(&self, key: &str, value: &str) {
        let db = self.db.clone();
        let k = key.to_owned();
        let v = value.to_owned();
        self.handle.spawn(async move {
            let _ = db.set_setting(&k, &v).await;
        });
    }

    fn create_note(&self, card: &LibraryCard, body: &str) {
        let db = self.db.clone();
        let id = card.id.clone();
        let input = CreateNoteInput {
            title: card.title.clone(),
            body: body.to_owned(),
            metadata: None,
            sample: None,
        };
        self.handle.spawn(async move {
            let _ = db.create_note_with_id(id, input).await;
        });
    }

    fn create_quote(&self, card: &LibraryCard, body: &str) {
        let db = self.db.clone();
        let id = card.id.clone();
        let input = CreateQuoteInput {
            body: body.to_owned(),
            attribution: card.description.clone(),
            source_url: card.source_url.clone(),
            metadata: None,
            sample: None,
        };
        self.handle.spawn(async move {
            let _ = db.create_quote_with_id(id, input).await;
        });
    }

    fn capture_url(&self, card: &LibraryCard) {
        let db = self.db.clone();
        let id = card.id.clone();
        let Some(url) = card.source_url.clone() else {
            return;
        };
        let input = CaptureUrlInput {
            source_url: url,
            capture_source: Some("desktop".to_owned()),
            title: card.title.clone(),
        };
        self.handle.spawn(async move {
            let _ = db.capture_url_with_id(id, input).await;
        });
    }

    fn update_item(&self, id: &str, title: Option<String>, body: String, note: String) {
        let db = self.db.clone();
        let input = UpdateItemInput {
            id: id.to_owned(),
            title,
            description: None,
            body: Some(body),
            body_format: None,
            note: Some(note),
            source_url: None,
            source_label: None,
            local_asset_path: None,
            thumbnail_path: None,
            metadata: None,
            metadata_patch: None,
        };
        self.handle.spawn(async move {
            let _ = db.update_item(input).await;
        });
    }

    fn set_archived(&self, id: &str, archived: bool) {
        let db = self.db.clone();
        let item_id = id.to_owned();
        self.handle.spawn(async move {
            let _ = db.set_archived(&item_id, archived).await;
        });
    }

    fn delete_item(&self, id: &str) {
        let db = self.db.clone();
        let item_id = id.to_owned();
        self.handle.spawn(async move {
            let _ = db.delete_item(&item_id).await;
        });
    }

    fn empty_trash(&self) {
        let db = self.db.clone();
        self.handle.spawn(async move {
            let _ = db.delete_archived().await;
        });
    }

    fn remove_samples(&self) {
        let db = self.db.clone();
        self.handle.spawn(async move {
            let _ = db.remove_samples().await;
        });
    }

    fn create_space(&self, space: &Space) {
        let db = self.db.clone();
        let id = space.id.clone();
        let input = CreateSpaceInput {
            name: space.name.clone(),
            color: Some(space.color),
            query: Some(space.query.clone()),
            kind: Some(space.kind),
        };
        self.handle.spawn(async move {
            let _ = db.create_space_with_id(id, input).await;
        });
    }

    fn update_space(&self, id: &str, name: Option<String>, color: Option<SpaceColor>) {
        let db = self.db.clone();
        let input = UpdateSpaceInput {
            id: id.to_owned(),
            name,
            color,
            query: None,
            position: None,
        };
        self.handle.spawn(async move {
            let _ = db.update_space(input).await;
        });
    }

    fn update_space_query(&self, id: &str, query: &SpaceQuery) {
        let db = self.db.clone();
        let input = UpdateSpaceInput {
            id: id.to_owned(),
            name: None,
            color: None,
            query: Some(query.clone()),
            position: None,
        };
        self.handle.spawn(async move {
            let _ = db.update_space(input).await;
        });
    }

    fn delete_space(&self, id: &str) {
        let db = self.db.clone();
        let space_id = id.to_owned();
        self.handle.spawn(async move {
            let _ = db.delete_space(&space_id).await;
        });
    }

    fn swap_spaces(&self, a: &str, b: &str) {
        let db = self.db.clone();
        let first = a.to_owned();
        let second = b.to_owned();
        self.handle.spawn(async move {
            let _ = db.swap_spaces(&first, &second).await;
        });
    }

    fn set_space_membership(&self, space_id: &str, item_id: &str, member: bool) {
        let db = self.db.clone();
        let sid = space_id.to_owned();
        let iid = item_id.to_owned();
        self.handle.spawn(async move {
            if member {
                let _ = db.add_to_space(&sid, &iid).await;
            } else {
                let _ = db.remove_from_space(&sid, &iid).await;
            }
        });
    }
}

/// Wraps a real [`SqlitePersistenceSink`] in an `Arc<dyn PersistenceSink>`.
#[must_use]
pub fn arc_sqlite_sink(db: LibraryDb, handle: tokio::runtime::Handle) -> Arc<dyn PersistenceSink> {
    Arc::new(SqlitePersistenceSink::new(db, handle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_library_larger_than_one_page_loads_whole() {
        let db = LibraryDb::open_in_memory().await.expect("db");
        for number in 0..205 {
            db.create_note(CreateNoteInput {
                title: Some(format!("Note {number}")),
                body: "body".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");
        }
        let library = snapshot_from_db(&db).await.expect("snapshot");
        assert_eq!(library.cards.len(), 205);
    }
}
