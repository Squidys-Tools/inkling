//! Embedded desktop backend bootstrap for the native Rune client.
//!
//! Starts Inkling's in-process SQLite library, `ConnectRPC` + `/mcp` loopback server,
//! multi-lane background jobs, and scheduled updater off the Rune render thread, then
//! bridges UI mutations directly through [`LiveDesktopSink`].

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use clap::Parser;
use inkling_ai::Embedder;
use inkling_app_state::backend::{
    PersistenceSink, SqlitePersistenceSink, apply_saved_preferences, snapshot_from_db,
};
use inkling_app_state::state::{BackendFeed, FeedSender};
use inkling_app_state::{InklingApp, LibraryAnswer, LibraryStore, UpdateChannel, UpdateOffer};
use inkling_core::{LibraryPaths, now_millis};
use inkling_db::LibraryDb;
use inkling_desktop::{DesktopConfig, DesktopError, RunningDesktopHost};
use inkling_jobs::files::{MAX_FILE_BYTES, NewFile, save_file};
use inkling_protocol::{
    CAPTURE_RECEIVER_PORTS, CardScope, LibraryCard, Space, SpaceColor, SpaceKind, SpaceQuery,
};
use inkling_search::{SearchOptions, search_library, space_page};
use inkling_server::extension::ExtensionAccess;
use inkling_server::state::AppState;
use inkling_updater::{
    InstallTarget, Package, UpdateChannel as UpdaterChannel, UpdateController, UpdatePhase,
    UpdateState,
};
use rune::{AppHandle, QuitCleanup, Tx, Waker};

use crate::folders;
use crate::links;
use crate::live;
use crate::screen::{self, RuneScreenHost};

static PENDING_INIT: OnceLock<Mutex<Option<InklingApp>>> = OnceLock::new();
static WAKER: OnceLock<Waker> = OnceLock::new();
/// The session the window is running on, held where Rune's quit hook can reach it.
static SESSION: Mutex<Option<LiveDesktopSession>> = Mutex::new(None);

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
    // The alias is what the Tauri app passes on when it updates into this one.
    #[arg(long, alias = "library-directory", env = "INKLING_LIBRARY_DIR")]
    pub library: Option<PathBuf>,

    /// Launch with the curated in-memory demo library instead of opening disk storage.
    #[arg(long)]
    pub demo: bool,

    /// Optional loopback port for the embedded `ConnectRPC` + `/mcp` receiver (`0` picks ephemeral).
    #[arg(long, env = "INKLING_PORT", default_value_t = 41930)]
    pub port: u16,

    /// Ports the browser extension looks on; only tests change them.
    #[arg(skip = CAPTURE_RECEIVER_PORTS.to_vec())]
    pub receiver_ports: Vec<u16>,

    /// `inkling://` links the system started the app with. The window is handed them; they are
    /// taken here so that they are not refused as unknown arguments.
    #[arg(hide = true)]
    pub links: Vec<String>,
}

/// Owns the live Tokio runtime and embedded backend host for the lifetime of the GUI window.
#[derive(Debug)]
pub struct LiveDesktopSession {
    runtime: tokio::runtime::Runtime,
    host: Option<RunningDesktopHost>,
    /// Set when a screenshot overlay could not be put on screen.
    no_overlay: Arc<AtomicBool>,
}

impl LiveDesktopSession {
    /// Gives screenshots the window to hide and the app to draw their overlays with. Without
    /// this they report that the screen can't be captured.
    pub fn attach_window(&self, window: AppHandle<InklingApp>) {
        if let Some(host) = &self.host {
            let capture = &host.state.screen;
            capture.set_host(Arc::new(RuneScreenHost::new(
                window,
                capture,
                Arc::clone(&self.no_overlay),
            )));
        }
    }

    /// Stops the backend and lets the updater install what it was waiting to.
    pub fn shutdown(mut self) {
        if let Some(host) = self.host.take() {
            // Quitting can start the new version of an update. It has to be able to claim
            // the app's name rather than hand its launch to this one.
            rune::release_instance();
            self.runtime.block_on(host.quit());
        }
    }

    /// Shows update progress in `window`, quits it when an install asks, and keeps the
    /// session for [`shutdown_kept_session`].
    pub fn keep_for(self, window: &AppHandle<InklingApp>) {
        if let Some(host) = &self.host {
            let mut states = host.state.updater.subscribe();
            let view = window.clone();
            self.runtime.spawn(async move {
                loop {
                    let state = states.borrow_and_update().clone();
                    view.update_if(move |app, _| show_update(app, &state));
                    if states.changed().await.is_err() {
                        break;
                    }
                }
            });
            let mut quit = host.state.updater.quit_requests();
            let window = window.clone();
            self.runtime.spawn(async move {
                if quit.wait_for(|quit| *quit).await.is_ok() {
                    window.quit();
                }
            });
        }
        if let Ok(mut slot) = SESSION.lock() {
            *slot = Some(self);
        }
    }
}

/// Shuts down the session [`LiveDesktopSession::keep_for`] holds. Safe to call twice:
/// macOS can end the process from the quit hook without `run` returning.
pub fn shutdown_kept_session() {
    if let Some(session) = SESSION.lock().ok().and_then(|mut slot| slot.take()) {
        session.shutdown();
    }
}

/// Rune's quit hook: runs [`shutdown_kept_session`] off the UI thread while the app waits.
pub fn on_quit_cleanup(_: &mut InklingApp, cleanup: QuitCleanup, _: &mut Tx) {
    std::thread::spawn(move || {
        shutdown_kept_session();
        cleanup.finish();
    });
}

/// Which installed copy this process is. Nothing packages this app for Windows yet.
fn install_target() -> Option<InstallTarget> {
    let package = if cfg!(target_os = "macos") {
        Package::MacApp
    } else if cfg!(target_os = "linux") {
        Package::AppImage
    } else {
        return None;
    };
    let env_path = |name| std::env::var_os(name).map(PathBuf::from);
    InstallTarget::detect(
        Some(package),
        &std::env::current_exe().ok()?,
        env_path("APPIMAGE").as_deref(),
        env_path("APPDIR").as_deref(),
    )
}

/// What the Updates tab says, and what it offers to do.
fn update_view(state: &UpdateState) -> (String, Option<UpdateOffer>) {
    let download = |version: &str| UpdateOffer::Download {
        version: version.to_owned(),
    };
    match &state.phase {
        UpdatePhase::Idle => (format!("inkling v{}", state.current_version), None),
        UpdatePhase::Checking => ("Checking for updates…".to_owned(), None),
        UpdatePhase::UpToDate => (format!("Up to date (v{}).", state.current_version), None),
        UpdatePhase::Available { release } => (
            format!("Update available: v{}", release.version),
            Some(download(&release.version)),
        ),
        UpdatePhase::Downloading {
            release,
            downloaded_bytes,
            total_bytes,
        } => {
            let percent = downloaded_bytes.saturating_mul(100) / (*total_bytes).max(1);
            (
                format!("Downloading v{} · {percent}%", release.version),
                None,
            )
        }
        UpdatePhase::Ready {
            release,
            install_error,
            ..
        } => (
            install_error.clone().unwrap_or_else(|| {
                format!("v{} downloaded and ready to install.", release.version)
            }),
            Some(UpdateOffer::Install {
                version: release.version.clone(),
            }),
        ),
        UpdatePhase::Installing { release } => (format!("Installing v{}…", release.version), None),
        UpdatePhase::Error {
            message,
            release: Some(release),
        } => (
            format!("Update download failed: {message}"),
            Some(download(&release.version)),
        ),
        UpdatePhase::Error { message, .. } => (format!("Update check failed: {message}"), None),
    }
}

/// Copies `state` into the settings, answering whether anything on screen changed.
fn show_update(app: &mut InklingApp, state: &UpdateState) -> bool {
    let (status, offer) = update_view(state);
    let channel = match state.channel {
        UpdaterChannel::Stable => UpdateChannel::Stable,
        UpdaterChannel::Nightly => UpdateChannel::Beta,
    };
    let settings = &mut app.settings;
    let changed = settings.update_status != status
        || settings.update_offer != offer
        || settings.update_channel != channel
        || settings.automatic_updates != state.automatic_updates;
    settings.update_status = status;
    settings.update_offer = offer;
    settings.update_channel = channel;
    settings.automatic_updates = state.automatic_updates;
    changed
}

const fn updater_channel(channel: UpdateChannel) -> UpdaterChannel {
    match channel {
        UpdateChannel::Stable => UpdaterChannel::Stable,
        UpdateChannel::Beta => UpdaterChannel::Nightly,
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
            no_overlay: Arc::default(),
        });
    }

    let lib_dir = resolve_library_dir(args.library.clone());
    let mut cfg = DesktopConfig::for_library(lib_dir.clone());
    cfg.bind_addr = SocketAddr::from(([127, 0, 0, 1], args.port));
    cfg.receiver_ports.clone_from(&args.receiver_ports);
    cfg.install_target = install_target();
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

    // Listen before reading, so a save that lands in between is not missed.
    let changes = host.state.changes.subscribe();

    // Captures an earlier version of the app left waiting on disk.
    let paths = LibraryPaths::new(&lib_dir);
    if let Err(err) = runtime.block_on(inkling_sync::drain_inbox(&host.state.db, &paths)) {
        tracing::warn!("the capture inbox could not be read: {err}");
    }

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
    let channel = app.settings.update_channel;
    show_update(&mut app, &runtime.block_on(host.state.updater.state()));

    let (feed_sender, feed) = BackendFeed::channel();
    let no_overlay = Arc::new(AtomicBool::new(false));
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
        extension: Arc::clone(&host.state.extension),
        handle: runtime.handle().clone(),
        state: host.state.clone(),
        feed: feed_sender.clone(),
        no_overlay: Arc::clone(&no_overlay),
    };
    app.settings.last_backup_label = sink.last_backup();
    // The sidebar counts each Trail by what its search finds, not by its words alone.
    for trail in &trails {
        sink.request_trail(trail);
    }
    // The updater starts on Stable and checks on its own, so hand it the app's channel.
    if app.settings.update_channel != channel {
        app.settings.update_channel = channel;
        sink.check_updates(channel);
    }
    app.set_persistence(Arc::new(sink));
    app.feed = Some(feed);
    runtime.spawn(live::follow_library(
        host.state.db.clone(),
        changes,
        feed_sender.clone(),
    ));
    runtime.spawn(folders::follow_folders(host.state.clone()));
    runtime.spawn(live::follow_browser(
        Arc::clone(&host.state.extension),
        feed_sender,
    ));

    stage_initial_app(app);
    Ok(LiveDesktopSession {
        runtime,
        host: Some(host),
        no_overlay,
    })
}

fn populate_desktop_settings(app: &mut InklingApp, lib_dir: &Path, host: &RunningDesktopHost) {
    app.settings.library_path_display = lib_dir.display().to_string();
    app.settings.receiver_port = host.receiver_addr.map_or(0, |addr| addr.port());
    app.settings.extension_connected = host.state.extension.is_connected();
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
    extension: Arc<ExtensionAccess>,
    handle: tokio::runtime::Handle,
    state: AppState,
    feed: FeedSender,
    no_overlay: Arc<AtomicBool>,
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

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_app_state::Route;
    use inkling_core::now_millis;
    use inkling_protocol::ItemKind;
    use inkling_protocol::SpaceKind;
    use inkling_protocol::rpc::CreateSpaceInput;
    use inkling_screenshots::capture::{Choice, Display, Frame, GrabError, ScreenHost};

    #[test]
    fn boots_real_embedded_desktop_session_and_exports_backup() {
        let dir = std::env::temp_dir().join(format!("inkling-app-host-test-{}", now_millis()));
        std::fs::create_dir_all(&dir).expect("tempdir");

        let args = DesktopArgs {
            library: Some(dir.clone()),
            demo: false,
            port: 0,
            receiver_ports: vec![0],
            links: Vec::new(),
        };
        let session = boot_desktop_session(&args).expect("boot embedded session");
        let mut app = take_staged_init();

        assert!(app.settings.receiver_port > 0);
        assert!(!app.settings.extension_connected);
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

    /// Applies what the backend sends until `done` holds, as the window does on each wake.
    fn wait_for(app: &mut InklingApp, done: impl Fn(&InklingApp) -> bool) {
        for _ in 0..250 {
            app.apply_backend_events();
            if done(app) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the window never heard about it: {app:?}");
    }

    #[test]
    fn a_browser_connects_and_its_saves_show_in_the_open_window() {
        let dir = tempfile::tempdir().expect("tempdir");
        let args = DesktopArgs {
            library: Some(dir.path().to_path_buf()),
            demo: false,
            port: 0,
            receiver_ports: vec![0],
            links: Vec::new(),
        };
        let session = boot_desktop_session(&args).expect("boot embedded session");
        let mut app = take_staged_init();
        let state = &session.host.as_ref().expect("live").state;

        let request = state.extension.request().expect("random").expect("request");
        wait_for(&mut app, |app| app.pairing_request.is_some());
        app.answer_pairing(true);
        assert!(app.pairing_request.is_none());
        wait_for(&mut app, |app| app.settings.extension_connected);
        assert!(matches!(
            state.extension.poll(&request),
            inkling_server::extension::PairingAnswer::Approved(_)
        ));

        let saved = session
            .runtime
            .block_on(
                state
                    .db
                    .create_note(inkling_protocol::rpc::CreateNoteInput {
                        title: Some("From the browser".to_owned()),
                        body: "A line worth keeping".to_owned(),
                        metadata: None,
                        sample: None,
                    }),
            )
            .expect("save");
        state.emit_item_changed(&saved.detail.id);
        wait_for(&mut app, |app| {
            app.library.card_by_id(&saved.detail.id).is_some()
        });
        assert_eq!(app.library.bodies[&saved.detail.id], "A line worth keeping");

        app.disconnect_browsers();
        assert!(!app.settings.extension_connected);

        session.shutdown();
    }

    #[test]
    fn a_link_saves_what_it_carries_and_then_points_at_it() {
        let dir = tempfile::tempdir().expect("tempdir");
        // What an earlier version left waiting on disk is picked up at start.
        std::fs::create_dir_all(dir.path().join("inbox")).expect("inbox");
        std::fs::write(
            dir.path().join("inbox").join("left.json"),
            r#"{"version":1,"receivedAt":"2026-12-01T00:00:00Z","source":"companion","payload":{"kind":"note","version":1,"text":"Left in the inbox"}}"#,
        )
        .expect("write");
        let args = DesktopArgs {
            library: Some(dir.path().to_path_buf()),
            demo: false,
            port: 0,
            receiver_ports: vec![0],
            links: Vec::new(),
        };
        let session = boot_desktop_session(&args).expect("boot embedded session");
        let mut app = take_staged_init();
        assert_eq!(app.library.cards.len(), 1);

        app.open_link("inkling://quote?body=Stay%20curious&author=Someone");
        wait_for(&mut app, |app| app.library.cards.len() == 2);
        assert_eq!(app.route, Route::Everything);

        // A page the library already holds is opened instead of saved twice.
        app.open_link("inkling://save?url=https%3A%2F%2Fexample.invalid%2Fpage");
        wait_for(&mut app, |app| app.library.cards.len() == 3);
        app.open_link("inkling://save?url=https%3A%2F%2Fexample.invalid%2Fpage");
        wait_for(&mut app, |app| matches!(app.route, Route::Item(_)));
        assert_eq!(app.library.cards.len(), 3);

        app.open_link("inkling://search?q=curious");
        wait_for(&mut app, |app| app.search.text == "curious");
        assert_eq!(app.route, Route::Everything);

        app.open_link("inkling://nonsense");
        wait_for(&mut app, |app| {
            app.toast.as_ref().is_some_and(|toast| toast.is_error)
        });

        session.shutdown();
    }

    #[test]
    fn auto_import_saves_what_arrives_in_the_watched_folder() {
        let dir = tempfile::tempdir().expect("tempdir");
        let shots = tempfile::tempdir().expect("shots");
        let args = DesktopArgs {
            library: Some(dir.path().to_path_buf()),
            demo: false,
            port: 0,
            receiver_ports: vec![0],
            links: Vec::new(),
        };
        let session = boot_desktop_session(&args).expect("boot embedded session");
        let mut app = take_staged_init();
        let state = &session.host.as_ref().expect("live").state;
        state.screenshots.lock().expect("lock").directories = vec![shots.path().to_path_buf()];

        app.settings.auto_capture_screenshots = true;
        app.sync_screenshot_import();
        std::thread::sleep(std::time::Duration::from_millis(300));
        image::RgbaImage::from_pixel(2, 2, image::Rgba([9, 9, 9, 255]))
            .save(shots.path().join("Screenshot 1.png"))
            .expect("write");
        wait_for(&mut app, |app| !app.library.cards.is_empty());
        assert_eq!(
            app.library.cards[0].source_label.as_deref(),
            Some("Screenshots")
        );

        session.shutdown();
    }

    /// A display of four white pixels, with no window system behind it.
    struct BlankScreen;

    impl ScreenHost for BlankScreen {
        fn grab(&self) -> Result<Vec<Frame>, GrabError> {
            Ok(vec![Frame {
                display: Display {
                    x: 0,
                    y: 0,
                    width: 2,
                    height: 2,
                    primary: true,
                },
                image: image::RgbaImage::from_pixel(2, 2, image::Rgba([255; 4])),
            }])
        }
        fn open_overlays(&self, _: &[Display]) -> Result<(), GrabError> {
            Ok(())
        }
        fn show_overlays(&self) {}
        fn finish(&self) {}
    }

    #[test]
    fn a_screenshot_lands_in_the_space_that_was_open() {
        let dir = tempfile::tempdir().expect("tempdir");
        let args = DesktopArgs {
            library: Some(dir.path().to_path_buf()),
            demo: false,
            port: 0,
            receiver_ports: vec![0],
            links: Vec::new(),
        };
        let session = boot_desktop_session(&args).expect("boot embedded session");
        let mut app = take_staged_init();

        // Without a window system, the person is told why nothing happened.
        app.take_screenshot();
        wait_for(&mut app, |app| {
            app.toast.as_ref().is_some_and(|toast| toast.is_error)
        });

        let state = &session.host.as_ref().expect("live").state;
        state.screen.set_host(Arc::new(BlankScreen));
        let space = session
            .runtime
            .block_on(state.db.create_space(CreateSpaceInput {
                name: "Shots".to_owned(),
                color: None,
                query: None,
                kind: Some(SpaceKind::Regular),
            }))
            .expect("space");
        app.toast = None;
        app.route = Route::Space(space.id.clone());
        app.take_screenshot();
        for _ in 0..250 {
            if state.screen.choose(Choice::Screen { overlay: None }) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        wait_for(&mut app, |app| {
            app.library.cards.iter().any(|card| {
                app.library
                    .space_members
                    .get(&space.id)
                    .is_some_and(|members| members.contains(&card.id))
            })
        });
        assert_eq!(app.library.cards[0].kind, "Image");
        assert!(app.toast.is_none());

        session.shutdown();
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
        let db_for_state = db.clone();
        let sink = LiveDesktopSink {
            inner: SqlitePersistenceSink::new(db.clone(), runtime.handle()),
            db,
            paths: LibraryPaths::new(&dir),
            updater: Arc::new(UpdateController::new("0.0.0", dir.join("updates"))),
            handle: runtime.handle().clone(),
            embedder: Arc::clone(&embedder),
            typed: Arc::default(),
            answers: Arc::default(),
            extension: Arc::new(ExtensionAccess::open(&dir)),
            state: AppState::new(db_for_state, LibraryPaths::new(&dir)),
            feed: BackendFeed::channel().0,
            no_overlay: Arc::default(),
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
            receiver_ports: vec![0],
            links: Vec::new(),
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

    #[test]
    fn offers_download_then_install_and_a_retry_after_a_failure() {
        let release = inkling_updater::ReleaseInfo {
            version: "9.0.0".to_owned(),
            tag_name: "v9.0.0".to_owned(),
            notes: String::new(),
            published_at: None,
            asset_name: "Inkling.AppImage".to_owned(),
            asset_url: "https://example.com/Inkling.AppImage".to_owned(),
            asset_size: 1,
            expected_sha256: None,
        };
        let mut app = InklingApp::new_empty();
        let mut state = UpdateState {
            current_version: "1.0.0".to_owned(),
            channel: UpdaterChannel::Nightly,
            automatic_updates: true,
            phase: UpdatePhase::Error {
                message: "no space left".to_owned(),
                release: Some(release.clone()),
            },
        };

        assert!(show_update(&mut app, &state));
        assert!(!show_update(&mut app, &state));
        assert_eq!(app.settings.update_channel, UpdateChannel::Beta);
        assert!(app.settings.automatic_updates);
        assert_eq!(
            app.settings.update_offer,
            Some(UpdateOffer::Download {
                version: "9.0.0".to_owned()
            })
        );

        state.phase = UpdatePhase::Ready {
            release,
            staged_path: PathBuf::from("staged"),
            install_error: None,
        };
        show_update(&mut app, &state);
        assert_eq!(
            app.settings.update_offer,
            Some(UpdateOffer::Install {
                version: "9.0.0".to_owned()
            })
        );
    }
}
