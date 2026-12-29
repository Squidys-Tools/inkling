//! Async SQLite persistence sink and snapshot loader for [`crate::state::InklingApp`].

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_db::repo::items::{LinkImportRecord, NewImportedLink};
use inkling_protocol::rpc::{
    CaptureUrlInput, CreateNoteInput, CreateQuoteInput, CreateSpaceInput, UpdateItemInput,
    UpdateSpaceInput,
};
use inkling_protocol::{
    CardScope, ImportedFrom, LastLinkImport, LibraryCard, LinkImportUndo, Space, SpaceColor,
    SpaceKind, SpaceQuery,
};
use inkling_rune_kit::InklingThemeMode;

use crate::state::{
    CardSize, LibraryAnswer, LibraryStore, ReaderWidth, SettingsState, UpdateChannel, UpdateOffer,
};

/// Async persistence bridge invoked by [`crate::state::InklingApp`] mutations.
pub trait PersistenceSink: Send + Sync {
    fn save_setting(&self, key: &str, value: &str);
    fn create_note(&self, card: &LibraryCard, body: &str);
    fn create_quote(&self, card: &LibraryCard, body: &str);
    /// Saves a link. `title` is one the person or an import gave; without it the
    /// page's own title is used once it has been read.
    fn capture_url(&self, card: &LibraryCard, title: Option<String>);
    /// Writes the fields that are `Some` and leaves the rest as stored. An empty
    /// title clears it.
    fn update_item(
        &self,
        id: &str,
        title: Option<String>,
        body: Option<String>,
        note: Option<String>,
    );
    fn set_archived(&self, id: &str, archived: bool);
    fn delete_item(&self, id: &str);
    fn empty_trash(&self);
    fn remove_samples(&self);
    fn create_space(&self, space: &Space);
    fn update_space(&self, id: &str, name: Option<String>, color: Option<SpaceColor>);
    fn update_space_query(&self, id: &str, query: &SpaceQuery);
    fn delete_space(&self, id: &str);
    fn reorder_spaces(&self, ids: &[String]);
    fn set_space_membership(&self, space_id: &str, item_id: &str, member: bool);

    /// Saves links from another app, and records them as the import Undo takes back.
    fn import_links(&self, _record: LinkImportRecord, _links: Vec<NewImportedLink>) {}

    /// The last import, while any of its links is still as it arrived.
    fn last_link_import(&self) -> Option<LastLinkImport> {
        None
    }

    /// Removes the links of `batch` that are still as they arrived.
    fn undo_link_import(&self, _batch: &str) -> Result<LinkImportUndo, String> {
        Err("Undo requires a connected local library.".to_owned())
    }

    /// Writes a backup into a new folder inside `destination` and returns a status summary.
    fn export_backup(&self, _destination: &Path) -> Result<String, String> {
        Err("Backup export requires a connected local library.".to_owned())
    }

    /// Lets the person choose part of the screen and saves it, into `space` when one is open.
    fn take_screenshot(&self, _space: Option<&str>) -> Result<(), String> {
        Err("Screenshots need the desktop app.".to_owned())
    }

    /// Starts or stops saving new pictures from the screenshots folder.
    fn set_screenshot_import(&self, _enabled: bool) {}

    /// Takes in an `inkling://` link; what to show for it arrives through the feed.
    fn open_link(&self, _url: &str) {}

    /// Answers a browser asking to connect. `Ok(false)` means it had stopped asking.
    fn answer_pairing(&self, _request: &str, _allow: bool) -> Result<bool, String> {
        Err("Connecting a browser requires a connected local library.".to_owned())
    }

    /// Makes every connected browser ask again.
    fn disconnect_browsers(&self) -> Result<(), String> {
        Err("Disconnecting browsers requires a connected local library.".to_owned())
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

    /// Asks for `query` by words and by meaning. The answer arrives in [`Self::take_answers`].
    fn request_search(&self, _query: &str) {}

    /// Asks what the Trail `space_id` holds now. The answer arrives in [`Self::take_answers`].
    fn request_trail(&self, _space_id: &str) {}

    /// Saves each file as the kind it is and queues the jobs that read it.
    fn add_files(&self, _files: &[std::path::PathBuf], _pile: Option<String>) {}

    /// [`PersistenceSink::add_files`] for a file that exists only in memory,
    /// such as a pasted picture.
    fn add_file_bytes(&self, _name: &str, _bytes: &[u8], _pile: Option<String>) {}

    /// The answers that arrived since the last call.
    fn take_answers(&self) -> Vec<LibraryAnswer> {
        Vec::new()
    }

    /// Runs an asynchronous or blocking software update check for `channel`.
    fn check_updates(&self, _channel: UpdateChannel) -> Option<String> {
        None
    }

    fn set_update_channel(&self, _channel: UpdateChannel) {}

    fn set_automatic_updates(&self, _enabled: bool) {}

    /// Downloads or installs `offer` without blocking; progress arrives as state changes.
    fn start_update(&self, _offer: &UpdateOffer) {}

    fn cancel_update(&self) {}
}

/// Loads the persisted appearance theme from `appearance.theme` if set in SQLite.
pub async fn load_saved_theme(db: &LibraryDb) -> Option<InklingThemeMode> {
    let raw = db.get_setting("appearance.theme").await.ok()??;
    InklingThemeMode::ALL
        .into_iter()
        .find(|mode| mode.label().eq_ignore_ascii_case(raw.trim()))
}

/// Applies all persisted desktop preferences stored in SQLite `settings` onto `settings` and `store`.
pub async fn apply_saved_preferences(
    db: &LibraryDb,
    settings: &mut SettingsState,
    store: &mut LibraryStore,
) {
    if let Some(theme) = load_saved_theme(db).await {
        settings.theme = theme;
    }
    if let Ok(Some(raw)) = db.get_setting("appearance.card_size").await {
        store.card_size = match raw.trim() {
            "small" => CardSize::Small,
            "large" => CardSize::Large,
            _ => CardSize::Medium,
        };
    }
    if let Ok(Some(raw)) = db.get_setting("reader.width").await {
        settings.reader_width = match raw.trim() {
            "narrow" => ReaderWidth::Narrow,
            "wide" => ReaderWidth::Wide,
            _ => ReaderWidth::Comfortable,
        };
    }
    if let Ok(Some(raw)) = db.get_setting("updates.channel").await {
        settings.update_channel = match raw.trim() {
            "beta" => UpdateChannel::Beta,
            _ => UpdateChannel::Stable,
        };
    }
    if let Ok(Some(raw)) = db.get_setting("general.launch_at_login").await {
        settings.launch_at_login = raw.trim() == "true";
    }
    if let Ok(Some(raw)) = db.get_setting("general.auto_capture_screenshots").await {
        settings.auto_capture_screenshots = raw.trim() == "true";
    }
    if let Ok(Some(raw)) = db.get_setting("general.reduced_motion").await {
        settings.reduced_motion_override = raw.trim() == "true";
    }
    if let Ok(Some(raw)) = db.get_setting("mcp.enabled").await {
        settings.mcp_enabled = raw.trim() != "false";
    }
    if let Ok(Some(raw)) = db.get_setting("agent_access_read").await {
        settings.agent_read_enabled = raw.trim().eq_ignore_ascii_case("true") || raw.trim() == "1";
    }
    if let Ok(Some(raw)) = db.get_setting("agent_access_save").await {
        settings.agent_save_enabled = raw.trim().eq_ignore_ascii_case("true") || raw.trim() == "1";
    }
}

/// Live `inkling-db` persistence sink backed by a single FIFO Tokio worker.
///
/// Writes execute in strict arrival order so dependent operations
/// (`create_note` -> `add_to_space` -> `update_item`) never race on SQLite foreign keys.
#[derive(Debug, Clone)]
pub struct SqlitePersistenceSink {
    tx: tokio::sync::mpsc::UnboundedSender<DbOp>,
}

enum DbOp {
    Flush(tokio::sync::oneshot::Sender<()>),
    SaveSetting {
        key: String,
        value: String,
    },
    CreateNote {
        id: String,
        input: CreateNoteInput,
    },
    CreateQuote {
        id: String,
        input: CreateQuoteInput,
    },
    CaptureUrl {
        id: String,
        input: CaptureUrlInput,
    },
    UpdateItem {
        input: Box<UpdateItemInput>,
    },
    SetArchived {
        id: String,
        archived: bool,
    },
    DeleteItem {
        id: String,
    },
    EmptyTrash,
    RemoveSamples,
    CreateSpace {
        id: String,
        input: CreateSpaceInput,
    },
    UpdateSpace {
        input: UpdateSpaceInput,
    },
    DeleteSpace {
        id: String,
    },
    ReorderSpaces {
        ids: Vec<String>,
    },
    SetSpaceMembership {
        space_id: String,
        item_id: String,
        member: bool,
    },
    ImportLinks {
        record: LinkImportRecord,
        links: Vec<NewImportedLink>,
    },
    ForgetLinkImport {
        batch: String,
    },
}

impl SqlitePersistenceSink {
    /// Creates a new ordered persistence sink bound to an opened [`LibraryDb`] and Tokio handle.
    #[must_use]
    pub fn new(db: LibraryDb, handle: &tokio::runtime::Handle) -> Self {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<DbOp>();
        handle.spawn(async move {
            while let Some(op) = rx.recv().await {
                match op {
                    DbOp::Flush(done) => {
                        let _ = done.send(());
                    }
                    DbOp::SaveSetting { key, value } => {
                        let _ = db.set_setting(&key, &value).await;
                    }
                    DbOp::CreateNote { id, input } => {
                        let _ = db.create_note_with_id(id, input).await;
                    }
                    DbOp::CreateQuote { id, input } => {
                        let _ = db.create_quote_with_id(id, input).await;
                    }
                    DbOp::CaptureUrl { id, input } => {
                        let _ = db.capture_url_with_id(id, input).await;
                    }
                    DbOp::UpdateItem { input } => {
                        let _ = db.update_item_from_user(*input).await;
                    }
                    DbOp::SetArchived { id, archived } => {
                        let _ = db.set_archived(&id, archived).await;
                    }
                    DbOp::DeleteItem { id } => {
                        let _ = db.delete_item(&id).await;
                    }
                    DbOp::EmptyTrash => {
                        let _ = db.delete_archived().await;
                    }
                    DbOp::RemoveSamples => {
                        let _ = db.remove_samples().await;
                    }
                    DbOp::CreateSpace { id, input } => {
                        let _ = db.create_space_with_id(id, input).await;
                    }
                    DbOp::UpdateSpace { input } => {
                        let _ = db.update_space(input).await;
                    }
                    DbOp::DeleteSpace { id } => {
                        let _ = db.delete_space(&id).await;
                    }
                    DbOp::ReorderSpaces { ids } => {
                        let _ = db.reorder_spaces(&ids).await;
                    }
                    DbOp::SetSpaceMembership {
                        space_id,
                        item_id,
                        member,
                    } => {
                        if member {
                            let _ = db.add_to_space(&space_id, &item_id).await;
                        } else {
                            let _ = db.remove_from_space(&space_id, &item_id).await;
                        }
                    }
                    DbOp::ImportLinks { record, links } => {
                        // First, so an import cut short by quitting can still be undone.
                        let _ = db.record_link_import(&record).await;
                        let mut saved = db.saved_pages().await.unwrap_or_default();
                        for link in links {
                            let _ = db.import_url(link, &mut saved).await;
                        }
                    }
                    DbOp::ForgetLinkImport { batch } => {
                        let _ = db.forget_link_import(&batch).await;
                    }
                }
            }
        });
        Self { tx }
    }

    /// Drops the record of an import that has been undone, after the writes queued before it.
    pub fn forget_link_import(&self, batch: &str) {
        let _ = self.tx.send(DbOp::ForgetLinkImport {
            batch: batch.to_owned(),
        });
    }

    /// Resolves once every write queued before this call has been made.
    pub fn flushed(&self) -> impl Future<Output = ()> + use<> {
        let (done, waiting) = tokio::sync::oneshot::channel();
        let sent = self.tx.send(DbOp::Flush(done)).is_ok();
        async move {
            if sent {
                let _ = waiting.await;
            }
        }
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

/// Reads every Space and which items each regular one holds.
pub async fn snapshot_spaces(
    db: &LibraryDb,
) -> Result<(Vec<Space>, HashMap<String, HashSet<String>>), String> {
    let spaces = db.list_spaces().await.map_err(|e| e.to_string())?;
    let mut members = HashMap::new();
    for space in &spaces {
        if space.kind == SpaceKind::Regular
            && let Ok(space_cards) = list_all_cards_in_scope(
                db,
                &CardScope::Space {
                    space_id: space.id.clone(),
                },
            )
            .await
        {
            let set = space_cards.into_iter().map(|c| c.id).collect();
            members.insert(space.id.clone(), set);
        }
    }
    Ok((spaces, members))
}

/// Reads all active cards, archived cards, spaces, bodies, articles, notes, and memberships from [`LibraryDb`].
pub async fn snapshot_from_db(db: &LibraryDb) -> Result<LibraryStore, String> {
    let mut cards = list_all_cards_in_scope(db, &CardScope::Active {}).await?;
    cards.extend(list_all_cards_in_scope(db, &CardScope::Archived {}).await?);

    let mut bodies = HashMap::new();
    let mut notes = HashMap::new();
    let mut articles = HashMap::new();
    let mut imports = HashMap::new();
    for card in &cards {
        if let Ok(Some(record)) = db.get_item(&card.id).await {
            if !record.detail.body.is_empty() {
                if card.has_article_content {
                    articles.insert(card.id.clone(), record.detail.body.clone());
                }
                bodies.insert(card.id.clone(), record.detail.body);
            }
            if let Some(imported) = record.detail.metadata.get(ImportedFrom::KEY)
                && let Ok(imported) = serde_json::from_value::<ImportedFrom>(imported.clone())
            {
                imports.insert(card.id.clone(), imported);
            }
            if !record.detail.note.is_empty() {
                notes.insert(card.id.clone(), record.detail.note);
            }
        }
    }

    let (spaces, space_members) = snapshot_spaces(db).await?;

    Ok(LibraryStore {
        cards,
        bodies,
        notes,
        articles,
        imports,
        spaces,
        space_members,
        ..LibraryStore::default()
    })
}

async fn list_all_cards_in_scope(
    db: &LibraryDb,
    scope: &CardScope,
) -> Result<Vec<LibraryCard>, String> {
    let mut out = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = db
            .list_cards(scope, cursor.as_deref(), 500)
            .await
            .map_err(|e| e.to_string())?;
        let next = page.next;
        out.extend(page.cards);
        match next {
            Some(c) if !c.is_empty() => cursor = Some(c),
            _ => break,
        }
    }
    Ok(out)
}

impl PersistenceSink for SqlitePersistenceSink {
    fn save_setting(&self, key: &str, value: &str) {
        let _ = self.tx.send(DbOp::SaveSetting {
            key: key.to_owned(),
            value: value.to_owned(),
        });
    }

    fn create_note(&self, card: &LibraryCard, body: &str) {
        let _ = self.tx.send(DbOp::CreateNote {
            id: card.id.clone(),
            input: CreateNoteInput {
                title: card.title.clone(),
                body: body.to_owned(),
                metadata: None,
                sample: card.metadata.sample,
            },
        });
    }

    fn create_quote(&self, card: &LibraryCard, body: &str) {
        let _ = self.tx.send(DbOp::CreateQuote {
            id: card.id.clone(),
            input: CreateQuoteInput {
                body: body.to_owned(),
                attribution: card.description.clone(),
                source_url: card.source_url.clone(),
                metadata: None,
                sample: card.metadata.sample,
            },
        });
    }

    fn capture_url(&self, card: &LibraryCard, title: Option<String>) {
        let Some(url) = card.source_url.clone() else {
            return;
        };
        let _ = self.tx.send(DbOp::CaptureUrl {
            id: card.id.clone(),
            input: CaptureUrlInput {
                source_url: url,
                capture_source: Some("desktop".to_owned()),
                title,
            },
        });
    }

    fn update_item(
        &self,
        id: &str,
        title: Option<String>,
        body: Option<String>,
        note: Option<String>,
    ) {
        let _ = self.tx.send(DbOp::UpdateItem {
            input: Box::new(UpdateItemInput {
                id: id.to_owned(),
                title,
                description: None,
                body,
                body_format: None,
                note,
                source_url: None,
                source_label: None,
                local_asset_path: None,
                thumbnail_path: None,
                metadata: None,
                metadata_patch: None,
            }),
        });
    }

    fn set_archived(&self, id: &str, archived: bool) {
        let _ = self.tx.send(DbOp::SetArchived {
            id: id.to_owned(),
            archived,
        });
    }

    fn delete_item(&self, id: &str) {
        let _ = self.tx.send(DbOp::DeleteItem { id: id.to_owned() });
    }

    fn empty_trash(&self) {
        let _ = self.tx.send(DbOp::EmptyTrash);
    }

    fn remove_samples(&self) {
        let _ = self.tx.send(DbOp::RemoveSamples);
    }

    fn create_space(&self, space: &Space) {
        let _ = self.tx.send(DbOp::CreateSpace {
            id: space.id.clone(),
            input: CreateSpaceInput {
                name: space.name.clone(),
                color: Some(space.color),
                query: Some(space.query.clone()),
                kind: Some(space.kind),
            },
        });
    }

    fn update_space(&self, id: &str, name: Option<String>, color: Option<SpaceColor>) {
        let _ = self.tx.send(DbOp::UpdateSpace {
            input: UpdateSpaceInput {
                id: id.to_owned(),
                name,
                color,
                query: None,
                position: None,
            },
        });
    }

    fn update_space_query(&self, id: &str, query: &SpaceQuery) {
        let _ = self.tx.send(DbOp::UpdateSpace {
            input: UpdateSpaceInput {
                id: id.to_owned(),
                name: None,
                color: None,
                query: Some(query.clone()),
                position: None,
            },
        });
    }

    fn delete_space(&self, id: &str) {
        let _ = self.tx.send(DbOp::DeleteSpace { id: id.to_owned() });
    }

    fn reorder_spaces(&self, ids: &[String]) {
        let _ = self.tx.send(DbOp::ReorderSpaces { ids: ids.to_vec() });
    }

    fn set_space_membership(&self, space_id: &str, item_id: &str, member: bool) {
        let _ = self.tx.send(DbOp::SetSpaceMembership {
            space_id: space_id.to_owned(),
            item_id: item_id.to_owned(),
            member,
        });
    }

    fn import_links(&self, record: LinkImportRecord, links: Vec<NewImportedLink>) {
        let _ = self.tx.send(DbOp::ImportLinks { record, links });
    }
}

/// Wraps a real [`SqlitePersistenceSink`] in an `Arc<dyn PersistenceSink>`.
#[must_use]
pub fn arc_sqlite_sink(db: LibraryDb, handle: &tokio::runtime::Handle) -> Arc<dyn PersistenceSink> {
    Arc::new(SqlitePersistenceSink::new(db, handle))
}
