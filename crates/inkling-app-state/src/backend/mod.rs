//! In-process SQLite persistence bridge (`inkling-db`) and curated demo seed builder.
//!
//! Keeps all SQLite I/O off the Rune render thread while letting live desktop runs and
//! `inkling-qa` integration tests persist real mutations to SQLite.

mod demo_seed;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_protocol::rpc::{
    CaptureUrlInput, CreateNoteInput, CreateQuoteInput, CreateSpaceInput, UpdateItemInput,
};
use inkling_protocol::{CardScope, LibraryCard, Space, SpaceKind};

use crate::state::LibraryStore;

pub use demo_seed::demo_library_store;

/// Async persistence bridge invoked by [`crate::state::InklingApp`] mutations.
pub trait PersistenceSink: Send + Sync {
    fn save_setting(&self, key: &str, value: &str);
    fn create_note(&self, card: &LibraryCard, body: &str);
    fn create_quote(&self, card: &LibraryCard, body: &str);
    fn capture_url(&self, card: &LibraryCard);
    fn update_item(&self, id: &str, title: Option<String>, body: String, note: String);
    fn set_archived(&self, id: &str, archived: bool);
    fn empty_trash(&self);
    fn create_space(&self, space: &Space);
    fn set_space_membership(&self, space_id: &str, item_id: &str, member: bool);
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

/// Reads all active cards, archived cards, spaces, bodies, and memberships from [`LibraryDb`].
pub async fn snapshot_from_db(db: &LibraryDb) -> Result<LibraryStore, String> {
    let active = db
        .list_cards(&CardScope::Active {}, None, 500)
        .await
        .map_err(|e| e.to_string())?;
    let archived = db
        .list_cards(&CardScope::Archived {}, None, 500)
        .await
        .map_err(|e| e.to_string())?;
    let spaces = db.list_spaces().await.map_err(|e| e.to_string())?;

    let mut cards = active.cards;
    cards.extend(archived.cards);

    let mut bodies = HashMap::new();
    for card in &cards {
        if let Ok(Some(record)) = db.get_item(&card.id).await
            && !record.detail.body.is_empty()
        {
            bodies.insert(card.id.clone(), record.detail.body);
        }
    }

    let mut space_members: HashMap<String, HashSet<String>> = HashMap::new();
    for space in &spaces {
        if space.kind == SpaceKind::Regular
            && let Ok(page) = db
                .list_cards(
                    &CardScope::Space {
                        space_id: space.id.clone(),
                    },
                    None,
                    500,
                )
                .await
        {
            let set = page.cards.into_iter().map(|c| c.id).collect();
            space_members.insert(space.id.clone(), set);
        }
    }

    Ok(LibraryStore {
        cards,
        bodies,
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
        let input = CreateNoteInput {
            title: card.title.clone(),
            body: body.to_owned(),
            metadata: None,
            sample: None,
        };
        self.handle.spawn(async move {
            let _ = db.create_note(input).await;
        });
    }

    fn create_quote(&self, card: &LibraryCard, body: &str) {
        let db = self.db.clone();
        let input = CreateQuoteInput {
            body: body.to_owned(),
            attribution: card.description.clone(),
            source_url: card.source_url.clone(),
            metadata: None,
            sample: None,
        };
        self.handle.spawn(async move {
            let _ = db.create_quote(input).await;
        });
    }

    fn capture_url(&self, card: &LibraryCard) {
        let db = self.db.clone();
        let Some(url) = card.source_url.clone() else {
            return;
        };
        let input = CaptureUrlInput {
            source_url: url,
            capture_source: Some("desktop".to_owned()),
            title: card.title.clone(),
        };
        self.handle.spawn(async move {
            let _ = db.capture_url(input).await;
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
            note: (!note.is_empty()).then_some(note),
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

    fn empty_trash(&self) {
        let db = self.db.clone();
        self.handle.spawn(async move {
            let _ = db.delete_archived().await;
        });
    }

    fn create_space(&self, space: &Space) {
        let db = self.db.clone();
        let input = CreateSpaceInput {
            name: space.name.clone(),
            color: Some(space.color),
            query: Some(space.query.clone()),
            kind: Some(space.kind),
        };
        self.handle.spawn(async move {
            let _ = db.create_space(input).await;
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
