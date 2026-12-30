//! Live desktop persistence sink bridging Rune UI mutations to SQLite, search, files, and updates.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use inkling_ai::Embedder;
use inkling_app_state::backend::{PersistenceSink, SqlitePersistenceSink, snapshot_from_db};
use inkling_app_state::state::{AiApp, BackendEvent, FeedSender};
use inkling_app_state::{LibraryAnswer, LibraryStore, UpdateChannel, UpdateOffer};
use inkling_core::{LibraryPaths, now_millis};
use inkling_db::repo::items::{LinkImportRecord, NewImportedLink};
use inkling_db::{DbError, LibraryDb};
use inkling_jobs::files::{MAX_FILE_BYTES, NewFile, save_file};
use inkling_protocol::{
    CardScope, LastLinkImport, LibraryCard, LinkImportUndo, SimilarityBy, Space, SpaceColor,
    SpaceQuery,
};
use inkling_search::{SearchOptions, search_library, space_page};
use inkling_server::extension::ExtensionAccess;
use inkling_server::state::AppState;
use inkling_updater::UpdateController;
use tokio::io::AsyncReadExt as _;

use super::WAKER;
use super::ai_apps::Connector;
use super::login::LoginSwitch;
use super::updates::updater_channel;
use crate::{folders, links, screen};

/// How long typing must rest before a search also looks by meaning.
const SEARCH_PAUSE: Duration = Duration::from_millis(250);
/// The most matches one search or Trail shows.
const SEARCH_LIMIT: u32 = 200;
/// More than the panel shows, so that trashed items leave enough behind.
const SIMILAR_LIMIT: u32 = 12;

pub(super) struct LiveDesktopSink {
    inner: SqlitePersistenceSink,
    db: LibraryDb,
    paths: LibraryPaths,
    updater: Arc<UpdateController>,
    extension: Arc<ExtensionAccess>,
    handle: tokio::runtime::Handle,
    state: AppState,
    feed: FeedSender,
    no_overlay: Arc<AtomicBool>,
    embedder: Arc<dyn Embedder>,
    /// Counts search requests, so a search that typing has passed by is dropped.
    typed: Arc<AtomicU64>,
    answers: Arc<Mutex<Vec<LibraryAnswer>>>,
    /// Set when this session may add or remove the system's login entry.
    login: Option<Arc<LoginSwitch>>,
    /// Set when this session may write other apps' MCP settings.
    connector: Option<Arc<Connector>>,
}

impl LiveDesktopSink {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        inner: SqlitePersistenceSink,
        db: LibraryDb,
        paths: LibraryPaths,
        updater: Arc<UpdateController>,
        extension: Arc<ExtensionAccess>,
        handle: tokio::runtime::Handle,
        state: AppState,
        feed: FeedSender,
        no_overlay: Arc<AtomicBool>,
        embedder: Arc<dyn Embedder>,
    ) -> Self {
        Self {
            inner,
            db,
            paths,
            updater,
            extension,
            handle,
            state,
            feed,
            no_overlay,
            embedder,
            typed: Arc::default(),
            answers: Arc::default(),
            login: None,
            connector: None,
        }
    }

    pub(super) fn with_connector(mut self, connector: Option<Arc<Connector>>) -> Self {
        self.connector = connector;
        self
    }

    pub(super) fn with_login_switch(mut self, login: Option<Arc<LoginSwitch>>) -> Self {
        self.login = login;
        self
    }
}

fn backup_age(millis: i64, items: u64) -> String {
    let when = match millis / 86_400_000 {
        ..=0 => "in the last day".to_owned(),
        1 => "1 day ago".to_owned(),
        days => format!("{days} days ago"),
    };
    let noun = if items == 1 { "item" } else { "items" };
    format!("Last backup {when} · {items} {noun}")
}

/// Reads what a Trail holds now and queues it for the window.
async fn answer_trail(
    db: &LibraryDb,
    embedder: &Arc<dyn Embedder>,
    answers: &Mutex<Vec<LibraryAnswer>>,
    space_id: String,
) {
    let scope = CardScope::Space {
        space_id: space_id.clone(),
    };
    if let Ok(page) = space_page(db, Some(embedder), &scope, None, SEARCH_LIMIT).await {
        let ids = page.cards.into_iter().map(|card| card.id).collect();
        deliver(answers, LibraryAnswer::Trail { space_id, ids });
    }
}

/// Saves one dropped file and returns its card.
async fn add_file(
    db: &LibraryDb,
    paths: &LibraryPaths,
    path: &Path,
) -> Result<(LibraryCard, bool), String> {
    let name = path
        .file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned());
    let failed = |why: String| format!("Couldn’t add {name}: {why}");
    let too_large = || {
        failed(format!(
            "it is larger than the {} MB limit",
            MAX_FILE_BYTES / (1024 * 1024)
        ))
    };
    let handle = tokio::fs::File::open(path)
        .await
        .map_err(|err| failed(err.to_string()))?;
    let found = handle
        .metadata()
        .await
        .map_err(|err| failed(err.to_string()))?;
    if !found.is_file() {
        return Err(failed("it is not a file".to_owned()));
    }
    if found.len() > MAX_FILE_BYTES as u64 {
        return Err(too_large());
    }
    // Bound the read itself so a file growing after `metadata()` cannot exhaust memory.
    let mut bytes = Vec::with_capacity(usize::try_from(found.len()).unwrap_or(0));
    handle
        .take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .await
        .map_err(|err| failed(err.to_string()))?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(too_large());
    }
    add_bytes(db, paths, &name, &bytes).await
}

/// Saves a file's contents under `name` and returns its card.
async fn add_bytes(
    db: &LibraryDb,
    paths: &LibraryPaths,
    name: &str,
    bytes: &[u8],
) -> Result<(LibraryCard, bool), String> {
    let failed = |why: String| format!("Couldn’t add {name}: {why}");
    let file = NewFile {
        name,
        bytes,
        ..NewFile::default()
    };
    let saved = save_file(db, paths, file)
        .await
        .map_err(|err| failed(err.to_string()))?;
    let card = db
        .cards_by_id(&[saved.detail.id])
        .await
        .map_err(|err| failed(err.to_string()))?
        .pop()
        .ok_or_else(|| failed("it was not saved".to_owned()))?;
    Ok((card, saved.existing))
}

/// What the window is told about a saved file, after filing it in `pile`.
async fn added(
    db: &LibraryDb,
    saved: Result<(LibraryCard, bool), String>,
    pile: Option<&String>,
    alone: bool,
) -> LibraryAnswer {
    match saved {
        Ok((card, existing)) => {
            let pile = match pile {
                Some(id) if db.add_to_space(id, &card.id).await.is_ok() => Some(id.clone()),
                _ => None,
            };
            LibraryAnswer::Added {
                card: Box::new(card),
                pile,
                existing,
                alone,
            }
        }
        Err(message) => LibraryAnswer::Failed(message),
    }
}

/// Queues an answer for the window and wakes it.
fn deliver(answers: &Mutex<Vec<LibraryAnswer>>, answer: LibraryAnswer) {
    if let Ok(mut queue) = answers.lock() {
        queue.push(answer);
    }
    if let Some(wake) = WAKER.get() {
        wake();
    }
}

impl PersistenceSink for LiveDesktopSink {
    fn request_search(&self, query: &str) {
        let turn = self.typed.fetch_add(1, Ordering::SeqCst) + 1;
        if query.is_empty() {
            return;
        }
        let query = query.to_owned();
        let (db, embedder) = (self.db.clone(), Arc::clone(&self.embedder));
        let (typed, answers) = (Arc::clone(&self.typed), Arc::clone(&self.answers));
        self.handle.spawn(async move {
            tokio::time::sleep(SEARCH_PAUSE).await;
            if typed.load(Ordering::SeqCst) != turn {
                return;
            }
            let options = SearchOptions {
                limit: SEARCH_LIMIT,
                semantic: true,
                instant: false,
            };
            // On failure the grid keeps the cards its own word filter shows.
            if let Ok(cards) = search_library(&db, Some(&embedder), &query, &options).await {
                let ids = cards.into_iter().map(|card| card.id).collect();
                deliver(&answers, LibraryAnswer::Query { query, ids });
            }
        });
    }

    fn request_trail(&self, space_id: &str) {
        let (db, embedder) = (self.db.clone(), Arc::clone(&self.embedder));
        let answers = Arc::clone(&self.answers);
        let space_id = space_id.to_owned();
        // A Trail just made or edited may still be on its way to the database.
        let written = self.inner.flushed();
        self.handle.spawn(async move {
            written.await;
            answer_trail(&db, &embedder, &answers, space_id).await;
        });
    }

    fn request_similar(&self, id: &str) {
        let db = self.db.clone();
        let answers = Arc::clone(&self.answers);
        let id = id.to_owned();
        // What was just typed into the item may still be on its way to the database.
        let written = self.inner.flushed();
        self.handle.spawn(async move {
            written.await;
            // A picture is like others it looks like; anything else, what it says.
            let looks = db
                .similar_items(&id, SimilarityBy::Image, SIMILAR_LIMIT)
                .await;
            let found = match looks {
                Ok(cards) if cards.is_empty() => {
                    db.similar_items(&id, SimilarityBy::Text, SIMILAR_LIMIT)
                        .await
                }
                looks => looks,
            };
            match found {
                Ok(cards) => {
                    let ids = cards.into_iter().map(|card| card.id).collect();
                    deliver(&answers, LibraryAnswer::Similar { id, ids });
                }
                // The panel keeps the cards it matches by their words.
                Err(error) => tracing::warn!(%error, "similar items could not be read"),
            }
        });
    }

    fn request_article(&self, id: &str) {
        let db = self.db.clone();
        let answers = Arc::clone(&self.answers);
        let id = id.to_owned();
        let written = self.inner.flushed();
        self.handle.spawn(async move {
            written.await;
            match formatted_article(&db, &id).await {
                Ok((markdown, pictures)) => deliver(
                    &answers,
                    LibraryAnswer::Article {
                        id,
                        markdown,
                        pictures,
                    },
                ),
                // The reader keeps the plain words.
                Err(error) => tracing::warn!(%error, "the article's shape could not be read"),
            }
        });
    }

    fn add_files(&self, files: &[PathBuf], pile: Option<String>) {
        let (db, paths) = (self.db.clone(), self.paths.clone());
        let answers = Arc::clone(&self.answers);
        let files = files.to_vec();
        // The Pile may have been made a moment ago.
        let written = self.inner.flushed();
        let alone = files.len() == 1;
        self.handle.spawn(async move {
            written.await;
            for file in files {
                let saved = add_file(&db, &paths, &file).await;
                deliver(&answers, added(&db, saved, pile.as_ref(), alone).await);
            }
        });
    }

    fn add_file_bytes(&self, name: &str, bytes: &[u8], pile: Option<String>) {
        let (db, paths) = (self.db.clone(), self.paths.clone());
        let answers = Arc::clone(&self.answers);
        let (name, bytes) = (name.to_owned(), bytes.to_vec());
        let written = self.inner.flushed();
        self.handle.spawn(async move {
            written.await;
            let saved = add_bytes(&db, &paths, &name, &bytes).await;
            deliver(&answers, added(&db, saved, pile.as_ref(), true).await);
        });
    }

    fn take_answers(&self) -> Vec<LibraryAnswer> {
        self.answers
            .lock()
            .map_or_default(|mut queue| std::mem::take(&mut *queue))
    }

    fn flush(&self) {
        self.handle.block_on(self.inner.flushed());
    }

    fn save_setting(&self, key: &str, value: &str) {
        self.inner.save_setting(key, value);
        if key == "general.launch_at_login"
            && let Some(login) = self.login.clone()
        {
            login.want(value == "true");
            let feed = self.feed.clone();
            self.handle.spawn_blocking(move || login.apply(&feed));
        }
    }
    fn create_note(&self, card: &LibraryCard, body: &str) {
        self.inner.create_note(card, body);
    }
    fn create_quote(&self, card: &LibraryCard, body: &str) {
        self.inner.create_quote(card, body);
    }
    fn capture_url(&self, card: &LibraryCard, title: Option<String>) {
        self.inner.capture_url(card, title);
    }
    fn update_item(
        &self,
        id: &str,
        title: Option<String>,
        body: Option<String>,
        note: Option<String>,
    ) {
        self.inner.update_item(id, title, body, note);
    }
    fn set_archived(&self, id: &str, archived: bool) {
        self.inner.set_archived(id, archived);
    }
    fn delete_item(&self, id: &str) {
        self.inner.delete_item(id);
    }
    fn empty_trash(&self) {
        self.inner.empty_trash();
    }
    fn remove_samples(&self) {
        self.inner.remove_samples();
    }
    fn create_space(&self, space: &Space) {
        self.inner.create_space(space);
    }
    fn update_space(&self, id: &str, name: Option<String>, color: Option<SpaceColor>) {
        self.inner.update_space(id, name, color);
    }
    fn update_space_query(&self, id: &str, query: &SpaceQuery) {
        self.inner.update_space_query(id, query);
        self.request_trail(id);
    }
    fn delete_space(&self, id: &str) {
        self.inner.delete_space(id);
    }
    fn reorder_spaces(&self, ids: &[String]) {
        self.inner.reorder_spaces(ids);
    }
    fn set_space_membership(&self, space_id: &str, item_id: &str, member: bool) {
        self.inner.set_space_membership(space_id, item_id, member);
    }

    fn import_links(&self, record: LinkImportRecord, links: Vec<NewImportedLink>) {
        self.inner.import_links(record, links);
    }

    fn last_link_import(&self) -> Option<LastLinkImport> {
        self.handle.block_on(self.inner.flushed());
        self.handle
            .block_on(inkling_sync::last_link_import(&self.db))
            .ok()?
    }

    fn undo_link_import(&self, batch: &str) -> Result<LinkImportUndo, String> {
        self.handle.block_on(self.inner.flushed());
        let plan = self
            .handle
            .block_on(inkling_sync::link_import_undo_plan(&self.db, batch))
            .map_err(|err| format!("Undo failed: {err}"))?;
        // The deleting happens behind the window, like any other delete.
        for id in &plan.removed {
            self.inner.delete_item(id);
        }
        self.inner.forget_link_import(batch);
        Ok(plan)
    }

    fn export_backup(&self, destination: &Path) -> Result<String, String> {
        // What was just typed or saved goes into the copy too.
        self.handle.block_on(self.inner.flushed());
        let summary = self
            .handle
            // The folder's name is stamped in UTC.
            .block_on(inkling_sync::export_library(
                &self.db,
                &self.paths,
                destination,
                0,
            ))
            .map_err(|err| format!("Backup failed: {err}"))?;
        Ok(format!(
            "Exported {} items to {}",
            summary.items, summary.directory
        ))
    }

    fn set_ai_app(&self, app: AiApp, on: bool) {
        if let Some(connector) = self.connector.clone() {
            let feed = self.feed.clone();
            self.handle
                .spawn_blocking(move || feed.send(connector.set(app, on)));
        }
    }

    fn refresh_ai_apps(&self) {
        if let Some(connector) = self.connector.clone() {
            let feed = self.feed.clone();
            self.handle.spawn_blocking(move || {
                feed.send(BackendEvent::AiApps {
                    connected: connector.connected(),
                    command: None,
                    said: None,
                })
            });
        }
    }

    fn open_link(&self, url: &str) {
        self.handle.spawn(links::open(
            self.state.clone(),
            url.to_owned(),
            self.feed.clone(),
        ));
    }

    fn set_screenshot_import(&self, enabled: bool) {
        folders::set_import(&self.state, enabled);
    }

    fn take_screenshot(&self, space: Option<&str>) -> Result<(), String> {
        self.handle.spawn(screen::take(
            self.state.clone(),
            space.map(ToOwned::to_owned),
            Arc::clone(&self.no_overlay),
            self.feed.clone(),
        ));
        Ok(())
    }

    fn answer_pairing(&self, request: &str, allow: bool) -> Result<bool, String> {
        self.extension
            .answer(request, allow)
            .map_err(|err| format!("Couldn't connect the browser: {err}"))
    }

    fn disconnect_browsers(&self) -> Result<(), String> {
        self.extension
            .disconnect_all()
            .map_err(|err| format!("Couldn't disconnect browsers: {err}"))
    }

    fn last_backup(&self) -> Option<String> {
        let last = self
            .handle
            .block_on(inkling_sync::last_export(&self.db))
            .ok()??;
        Some(backup_age(now_millis() - last.exported_at, last.items))
    }

    fn restore_backup(&self, folder: &Path) -> Result<(String, LibraryStore), String> {
        self.handle.block_on(self.inner.flushed());
        self.handle.block_on(async {
            let report = inkling_sync::import_library(&self.db, &self.paths, folder)
                .await
                .map_err(|err| format!("Restore failed: {err}"))?;
            let summary = format!(
                "Restored {} items and {} Piles and Trails. {} items were already here.",
                report.imported_items, report.imported_spaces, report.skipped_duplicate_items
            );
            Ok((summary, snapshot_from_db(&self.db).await?))
        })
    }

    fn check_updates(&self, channel: UpdateChannel) -> Option<String> {
        let updater = Arc::clone(&self.updater);
        self.handle.spawn(async move {
            updater.set_channel(updater_channel(channel)).await;
            updater.check_now().await;
            updater.start_automatic_download().await;
        });
        Some("Checking for updates…".to_owned())
    }

    fn set_update_channel(&self, channel: UpdateChannel) {
        let updater = Arc::clone(&self.updater);
        self.handle.spawn(async move {
            updater.set_channel(updater_channel(channel)).await;
        });
    }

    fn set_automatic_updates(&self, enabled: bool) {
        let updater = Arc::clone(&self.updater);
        self.handle.spawn(async move {
            updater.set_automatic_updates(enabled).await;
            updater.start_automatic_download().await;
        });
    }

    fn cancel_update(&self) {
        let updater = Arc::clone(&self.updater);
        self.handle.spawn(async move {
            updater.cancel_download().await;
        });
    }

    fn start_update(&self, offer: &UpdateOffer) {
        let updater = Arc::clone(&self.updater);
        let offer = offer.clone();
        self.handle.spawn(async move {
            match offer {
                // A failure lands in the updater's state, which the tab shows.
                UpdateOffer::Download { .. } => {
                    let _ = updater.download_available().await;
                }
                UpdateOffer::Install { version } => {
                    updater.install(&version).await;
                }
            }
        });
    }
}

/// The saved page of `id` as Markdown, while its words are still the ones saved with it,
/// and the files of the pictures it shows.
async fn formatted_article(
    db: &LibraryDb,
    id: &str,
) -> Result<(Option<String>, Vec<String>), DbError> {
    let Some(html) = db.get_article_html(id).await? else {
        return Ok((None, Vec::new()));
    };
    let Some(record) = db.get_item(id).await? else {
        return Ok((None, Vec::new()));
    };
    let body = record.detail.body;
    // Metadata can come from an import, so only files in the item's own folder are opened.
    let folder = format!("assets/items/{id}/");
    let kept: HashMap<String, String> = record
        .detail
        .metadata
        .get("localImages")
        .and_then(serde_json::Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(url, path)| {
            let path = path.as_str()?;
            let name = path.strip_prefix(&folder)?;
            (!name.contains(['/', '\\']) && name != "..").then(|| (url.clone(), path.to_owned()))
        })
        .collect();
    // Reading a long page takes a moment, which other work need not wait out.
    let read = tokio::task::spawn_blocking(move || {
        let markdown = inkling_ingest::formatted_article(&html, &body, &kept);
        let shown = markdown.as_deref().map_or_else(Vec::new, |markdown| {
            let mut shown: Vec<String> = kept.into_values().collect();
            shown.retain(|path| markdown.contains(path.as_str()));
            shown
        });
        (markdown, shown)
    });
    Ok(read.await.unwrap_or_default())
}
