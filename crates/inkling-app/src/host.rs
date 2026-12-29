//! Embedded desktop backend bootstrap for the native Rune client.
//!
//! Starts Inkling's in-process SQLite library, `ConnectRPC` + `/mcp` loopback server,
//! multi-lane background jobs, and scheduled updater off the Rune render thread, then
//! bridges UI mutations directly through [`LiveDesktopSink`].

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use clap::Parser;
use inkling_ai::Embedder;
use inkling_app_state::backend::{
    PersistenceSink, SqlitePersistenceSink, apply_saved_preferences, snapshot_from_db,
};
use inkling_app_state::{InklingApp, LibraryAnswer, LibraryStore, UpdateChannel};
use inkling_core::{LibraryPaths, now_millis};
use inkling_db::LibraryDb;
use inkling_desktop::{DesktopConfig, DesktopError, RunningDesktopHost};
use inkling_jobs::files::{MAX_FILE_BYTES, NewFile, save_file};
use inkling_protocol::{CardScope, LibraryCard, Space, SpaceColor, SpaceKind, SpaceQuery};
use inkling_search::{SearchOptions, search_library, space_page};
use inkling_updater::{UpdateChannel as UpdaterChannel, UpdateController, UpdatePhase};
use rune::Waker;

static PENDING_INIT: OnceLock<Mutex<Option<InklingApp>>> = OnceLock::new();
static WAKER: OnceLock<Waker> = OnceLock::new();

/// How long typing must rest before a search also looks by meaning.
const SEARCH_PAUSE: Duration = Duration::from_millis(250);
/// The most matches one search or Trail shows.
const SEARCH_LIMIT: u32 = 200;

/// Keeps the window's waker, so an answer that arrives while it rests gets drawn.
pub fn set_waker(waker: Waker) {
    let _ = WAKER.set(waker);
}

/// Command-line flags accepted by the native desktop binary.
#[derive(Debug, Parser)]
#[command(
    name = "inkling",
    version,
    about = "Inkling native desktop application"
)]
pub struct DesktopArgs {
    /// Local library directory path (defaults to `$HOME/.inkling`).
    #[arg(long, env = "INKLING_LIBRARY_DIR")]
    pub library: Option<PathBuf>,

    /// Launch with the curated in-memory demo library instead of opening disk storage.
    #[arg(long)]
    pub demo: bool,

    /// Optional loopback port for the embedded `ConnectRPC` + `/mcp` receiver (`0` picks ephemeral).
    #[arg(long, env = "INKLING_PORT", default_value_t = 41930)]
    pub port: u16,
}

/// Owns the live Tokio runtime and embedded backend host for the lifetime of the GUI window.
#[derive(Debug)]
pub struct LiveDesktopSession {
    runtime: tokio::runtime::Runtime,
    host: Option<RunningDesktopHost>,
}

impl LiveDesktopSession {
    /// Gracefully stops the embedded loopback server, job workers, and update scheduler.
    pub fn shutdown(mut self) {
        if let Some(host) = self.host.take() {
            self.runtime.block_on(host.shutdown());
        }
    }
}

/// Resolves the canonical local library directory (`$HOME/.inkling` by default).
#[must_use]
pub fn resolve_library_dir(override_dir: Option<PathBuf>) -> PathBuf {
    override_dir.unwrap_or_else(|| {
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map_or_else(
                || PathBuf::from(".inkling"),
                |home| PathBuf::from(home).join(".inkling"),
            )
    })
}

/// Boots the embedded backend, loads persisted library state + theme, and stages it for `App::new`.
///
/// # Errors
/// Returns an error if the Tokio runtime or SQLite/server bootstrap fails.
pub fn boot_desktop_session(args: &DesktopArgs) -> Result<LiveDesktopSession, DesktopError> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    if args.demo {
        stage_initial_app(crate::default_init());
        return Ok(LiveDesktopSession {
            runtime,
            host: None,
        });
    }

    let lib_dir = resolve_library_dir(args.library.clone());
    let mut cfg = DesktopConfig::for_library(lib_dir.clone());
    cfg.bind_addr = SocketAddr::from(([127, 0, 0, 1], args.port));
    // Only for the default library: naming a folder asks for that one.
    if args.library.is_none() {
        cfg.earlier_libraries
            .extend(inkling_core::earlier_app_library());
    }

    let mut host = match runtime.block_on(RunningDesktopHost::start(cfg.clone())) {
        Ok(host) => host,
        Err(DesktopError::Io(_)) if args.port != 0 => {
            cfg.bind_addr = SocketAddr::from(([127, 0, 0, 1], 0));
            runtime.block_on(RunningDesktopHost::start(cfg))?
        }
        Err(err) => return Err(err),
    };

    // The cards are read once, so an earlier library has to be in first.
    runtime.block_on(host.earlier_library_brought_over());

    let mut app = InklingApp::new_empty();
    app.library = runtime
        .block_on(snapshot_from_db(&host.state.db))
        .unwrap_or_default();
    runtime.block_on(apply_saved_preferences(
        &host.state.db,
        &mut app.settings,
        &mut app.library,
    ));
    populate_desktop_settings(&mut app, &lib_dir, &host);

    let trails: Vec<String> = app
        .library
        .spaces
        .iter()
        .filter(|space| space.kind == SpaceKind::Smart)
        .map(|space| space.id.clone())
        .collect();
    let sink = LiveDesktopSink {
        embedder: Arc::clone(&host.state.embedder),
        typed: Arc::default(),
        answers: Arc::default(),
        inner: SqlitePersistenceSink::new(host.state.db.clone(), runtime.handle()),
        db: host.state.db.clone(),
        paths: LibraryPaths::new(&lib_dir),
        updater: Arc::clone(&host.state.updater),
        handle: runtime.handle().clone(),
    };
    app.settings.last_backup_label = sink.last_backup();
    // The sidebar counts each Trail by what its search finds, not by its words alone.
    for trail in &trails {
        sink.request_trail(trail);
    }
    app.set_persistence(Arc::new(sink));

    stage_initial_app(app);
    Ok(LiveDesktopSession {
        runtime,
        host: Some(host),
    })
}

fn populate_desktop_settings(app: &mut InklingApp, lib_dir: &Path, host: &RunningDesktopHost) {
    app.settings.library_path_display = lib_dir.display().to_string();
    app.settings.receiver_port = host.bound_addr.port();
    app.settings.extension_connected = true;
    app.settings.pairing_token_preview = mask_token(&host.info.pairing_token);
    app.settings
        .mcp_endpoint
        .clone_from(&host.info.mcp_http_url);
    app.settings.database_size_label = format_db_size(&LibraryPaths::new(lib_dir).database());
}

/// Takes the staged [`InklingApp`] prepared by [`boot_desktop_session`].
#[must_use]
pub fn take_staged_init() -> InklingApp {
    PENDING_INIT
        .get()
        .and_then(|lock| lock.lock().ok())
        .and_then(|mut slot| slot.take())
        .unwrap_or_else(InklingApp::new_empty)
}

/// Stages an error state when the embedded backend cannot open the local library.
pub fn stage_boot_error(message: impl Into<String>) {
    let mut app = InklingApp::new_empty();
    app.library.error_banner = Some(message.into());
    stage_initial_app(app);
}

fn stage_initial_app(app: InklingApp) {
    let lock = PENDING_INIT.get_or_init(|| Mutex::new(None));
    if let Ok(mut slot) = lock.lock() {
        *slot = Some(app);
    }
}

fn mask_token(token: &str) -> String {
    let prefix: String = token.chars().take(8).collect();
    if prefix.is_empty() {
        "ink_local_••••••••".to_owned()
    } else {
        format!("{prefix}••••••••")
    }
}

fn format_db_size(db_path: &Path) -> String {
    let bytes = std::fs::metadata(db_path).map_or(0, |m| m.len());
    if bytes >= 1024 * 1024 {
        #[allow(clippy::cast_precision_loss)]
        let mb = bytes as f64 / (1024.0 * 1024.0);
        format!("{mb:.1} MB · SQLite WAL + FTS5")
    } else {
        let kb = (bytes / 1024).max(1);
        format!("{kb} KB · SQLite WAL + FTS5")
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

struct LiveDesktopSink {
    inner: SqlitePersistenceSink,
    db: LibraryDb,
    paths: LibraryPaths,
    updater: Arc<UpdateController>,
    handle: tokio::runtime::Handle,
    embedder: Arc<dyn Embedder>,
    /// Counts search requests, so a search that typing has passed by is dropped.
    typed: Arc<AtomicU64>,
    answers: Arc<Mutex<Vec<LibraryAnswer>>>,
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
) -> Result<LibraryCard, String> {
    let name = path
        .file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned());
    let failed = |why: String| format!("Couldn’t add {name}: {why}");
    let found = tokio::fs::metadata(path)
        .await
        .map_err(|err| failed(err.to_string()))?;
    if !found.is_file() {
        return Err(failed("it is not a file".to_owned()));
    }
    // Checked before reading, so a huge file never reaches memory.
    if found.len() > MAX_FILE_BYTES as u64 {
        return Err(failed(format!(
            "it is larger than the {} MB limit",
            MAX_FILE_BYTES / (1024 * 1024)
        )));
    }
    let bytes = tokio::fs::read(path)
        .await
        .map_err(|err| failed(err.to_string()))?;
    let file = NewFile {
        name: &name,
        bytes: &bytes,
        ..NewFile::default()
    };
    let saved = save_file(db, paths, file)
        .await
        .map_err(|err| failed(err.to_string()))?;
    db.cards_by_id(&[saved.detail.id])
        .await
        .map_err(|err| failed(err.to_string()))?
        .pop()
        .ok_or_else(|| failed("it was not saved".to_owned()))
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

    fn add_files(&self, files: &[PathBuf], pile: Option<String>) {
        let (db, paths) = (self.db.clone(), self.paths.clone());
        let answers = Arc::clone(&self.answers);
        let files = files.to_vec();
        // The Pile may have been made a moment ago.
        let written = self.inner.flushed();
        self.handle.spawn(async move {
            written.await;
            for file in files {
                deliver(
                    &answers,
                    match add_file(&db, &paths, &file).await {
                        Ok(card) => {
                            let pile = match &pile {
                                Some(id) if db.add_to_space(id, &card.id).await.is_ok() => {
                                    pile.clone()
                                }
                                _ => None,
                            };
                            LibraryAnswer::Added {
                                card: Box::new(card),
                                pile,
                            }
                        }
                        Err(message) => LibraryAnswer::Failed(message),
                    },
                );
            }
        });
    }

    fn take_answers(&self) -> Vec<LibraryAnswer> {
        self.answers
            .lock()
            .map_or_default(|mut queue| std::mem::take(&mut *queue))
    }

    fn save_setting(&self, key: &str, value: &str) {
        self.inner.save_setting(key, value);
    }
    fn create_note(&self, card: &LibraryCard, body: &str) {
        self.inner.create_note(card, body);
    }
    fn create_quote(&self, card: &LibraryCard, body: &str) {
        self.inner.create_quote(card, body);
    }
    fn capture_url(&self, card: &LibraryCard) {
        self.inner.capture_url(card);
    }
    fn update_item(&self, id: &str, title: Option<String>, body: String, note: String) {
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
    fn swap_spaces(&self, a: &str, b: &str) {
        self.inner.swap_spaces(a, b);
    }
    fn set_space_membership(&self, space_id: &str, item_id: &str, member: bool) {
        self.inner.set_space_membership(space_id, item_id, member);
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
        let target_channel = match channel {
            UpdateChannel::Stable => UpdaterChannel::Stable,
            UpdateChannel::Beta => UpdaterChannel::Nightly,
        };
        let updater = Arc::clone(&self.updater);
        let state = self.handle.block_on(async move {
            updater.set_channel(target_channel).await;
            updater.check_now().await
        });
        let msg = match state.phase {
            UpdatePhase::Available { release } => {
                format!("Update available: v{}", release.version)
            }
            UpdatePhase::Ready { release, .. } => {
                format!("v{} downloaded and ready to install.", release.version)
            }
            UpdatePhase::Error { message } => format!("Update check failed: {message}"),
            _ => format!("Up to date (v{}).", env!("CARGO_PKG_VERSION")),
        };
        Some(msg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_core::now_millis;
    use inkling_protocol::ItemKind;

    #[test]
    fn boots_real_embedded_desktop_session_and_exports_backup() {
        let dir = std::env::temp_dir().join(format!("inkling-app-host-test-{}", now_millis()));
        std::fs::create_dir_all(&dir).expect("tempdir");

        let args = DesktopArgs {
            library: Some(dir.clone()),
            demo: false,
            port: 0,
        };
        let session = boot_desktop_session(&args).expect("boot embedded session");
        let mut app = take_staged_init();

        assert!(app.settings.receiver_port > 0);
        assert!(app.settings.extension_connected);
        assert!(app.settings.mcp_endpoint.ends_with("/mcp"));
        assert_eq!(app.library.cards.len(), 0);

        app.create_untitled_note_and_open();
        app.export_library_backup(&dir.join("backups"));
        assert!(
            app.toast
                .as_ref()
                .is_some_and(|t| !t.is_error && t.message.contains("Exported")),
            "expected successful backup toast, got {:?}",
            app.toast
        );

        session.shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Stands in for the real model: everything about baking means the same thing.
    struct Meanings;

    impl Embedder for Meanings {
        fn model_id(&self) -> &'static str {
            "meanings"
        }

        fn dimensions(&self) -> usize {
            2
        }

        fn embed(&self, text: &str) -> Result<Vec<f32>, inkling_ai::AiError> {
            let baking = ["sourdough", "loaf", "baking", "bread"]
                .iter()
                .any(|word| text.to_lowercase().contains(word));
            Ok(if baking {
                vec![1.0, 0.0]
            } else {
                vec![0.0, 1.0]
            })
        }

        fn similarity_floor(&self) -> f32 {
            0.5
        }
    }

    #[test]
    fn searches_and_trails_find_a_note_by_meaning() {
        let dir = std::env::temp_dir().join(format!("inkling-app-search-test-{}", now_millis()));
        let runtime = tokio::runtime::Runtime::new().expect("runtime");
        let embedder: Arc<dyn Embedder> = Arc::new(Meanings);
        let db = runtime.block_on(async {
            let (db, _) = SqlitePersistenceSink::load_library_store(&dir)
                .await
                .expect("library");
            let note = db
                .create_note(inkling_protocol::rpc::CreateNoteInput {
                    title: Some("Starter".to_owned()),
                    body: "Feed it daily, then make a crusty loaf.".to_owned(),
                    metadata: None,
                    sample: None,
                })
                .await
                .expect("note");
            let vector = embedder.embed("loaf").expect("embed");
            db.upsert_embedding(
                &note.detail.id,
                inkling_protocol::rpc::SimilarityBy::Text,
                embedder.model_id(),
                &vector,
            )
            .await
            .expect("vector");
            db.create_space_with_id(
                "kitchen".to_owned(),
                inkling_protocol::rpc::CreateSpaceInput {
                    name: "Kitchen".to_owned(),
                    color: None,
                    query: Some(inkling_protocol::SpaceQuery {
                        kind: None,
                        text: Some("baking bread".to_owned()),
                    }),
                    kind: Some(SpaceKind::Smart),
                },
            )
            .await
            .expect("trail");
            db
        });
        let sink = LiveDesktopSink {
            inner: SqlitePersistenceSink::new(db.clone(), runtime.handle()),
            db,
            paths: LibraryPaths::new(&dir),
            updater: Arc::new(UpdateController::new("0.0.0", dir.join("updates"))),
            handle: runtime.handle().clone(),
            embedder,
            typed: Arc::default(),
            answers: Arc::default(),
        };

        sink.request_search("sourdough");
        sink.request_search("baking bread");
        sink.request_trail("kitchen");
        let mut answers = Vec::new();
        for _ in 0..100 {
            answers.extend(sink.take_answers());
            if answers.len() == 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        // Only the latest search is answered, and no word of it is in the note.
        assert_eq!(answers.len(), 2, "{answers:?}");
        for answer in answers {
            match answer {
                LibraryAnswer::Query { query, ids } => {
                    assert_eq!(query, "baking bread");
                    assert_eq!(ids.len(), 1);
                }
                LibraryAnswer::Trail { space_id, ids } => {
                    assert_eq!(space_id, "kitchen");
                    assert_eq!(ids.len(), 1);
                }
                other => panic!("unexpected {other:?}"),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_dropped_file_becomes_a_card_of_its_kind() {
        let dir = std::env::temp_dir().join(format!("inkling-app-drop-test-{}", now_millis()));
        std::fs::create_dir_all(&dir).expect("tempdir");
        let picture = dir.join("sketch.png");
        std::fs::write(&picture, b"\x89PNG\r\n\x1a\n").expect("file");
        let args = DesktopArgs {
            library: Some(dir.join("library")),
            demo: false,
            port: 0,
        };
        let session = boot_desktop_session(&args).expect("boot embedded session");
        let mut app = take_staged_init();

        app.open_new_space();
        app.new_space.name = rune::TextEdit::new("Sketches");
        app.submit_new_space();
        let pile = app.library.spaces[0].id.clone();

        app.add_files(&[picture, dir.join("missing.pdf")]);
        for _ in 0..100 {
            app.sync_library();
            if app.toast.as_ref().is_some_and(|toast| toast.is_error) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        assert_eq!(app.library.cards.len(), 1);
        assert_eq!(
            ItemKind::parse_or_default(&app.library.cards[0].kind),
            ItemKind::Image
        );
        assert_eq!(app.library.cards[0].title.as_deref(), Some("sketch.png"));
        assert!(app.library.space_members[&pile].contains(&app.library.cards[0].id));
        assert!(
            app.toast
                .as_ref()
                .is_some_and(|toast| toast.is_error && toast.message.contains("missing.pdf"))
        );

        session.shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
