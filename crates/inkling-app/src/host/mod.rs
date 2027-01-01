//! Embedded desktop backend bootstrap for the native Rune client.
//!
//! Starts Inkling's in-process SQLite library, `ConnectRPC` + `/mcp` loopback server,
//! multi-lane background jobs, and scheduled updater off the Rune render thread, then
//! bridges UI mutations directly through [`LiveDesktopSink`].

mod agent;
mod ai_apps;
mod login;
mod sink;
mod updates;

pub use agent::run_mcp_bridge;

#[cfg(test)]
mod tests;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};

use clap::Parser;
use inkling_app_state::InklingApp;
use inkling_app_state::backend::{
    PersistenceSink, SqlitePersistenceSink, apply_saved_preferences, snapshot_from_db,
};
use inkling_app_state::state::BackendFeed;
use inkling_app_state::state::{AiApps, SettingsState};
use inkling_core::LibraryPaths;
use inkling_core::logging::LOG_FILE;
use inkling_desktop::{DesktopConfig, DesktopError, RunningDesktopHost};
use inkling_protocol::{CAPTURE_RECEIVER_PORTS, SpaceKind};
use rune::{AppHandle, QuitCleanup, Tx, Waker, WindowPlacement};

use crate::folders;
use crate::live;
use crate::screen::RuneScreenHost;

use self::sink::LiveDesktopSink;
use self::updates::{install_target, show_update};

static PENDING_INIT: OnceLock<Mutex<Option<InklingApp>>> = OnceLock::new();
pub(super) static WAKER: OnceLock<Waker> = OnceLock::new();
/// The session the window is running on, held where Rune's quit hook can reach it.
static SESSION: Mutex<Option<LiveDesktopSession>> = Mutex::new(None);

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
    pub(super) runtime: tokio::runtime::Runtime,
    pub(super) host: Option<RunningDesktopHost>,
    /// Set when a screenshot overlay could not be put on screen.
    no_overlay: Arc<AtomicBool>,
    /// Where the window was last left.
    window: Option<WindowPlacement>,
}

impl LiveDesktopSession {
    /// Where to open the window, if it has been open before.
    #[must_use]
    pub fn window_placement(&self) -> Option<WindowPlacement> {
        self.window
    }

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
pub fn on_quit_cleanup(app: &mut InklingApp, cleanup: QuitCleanup, _: &mut Tx) {
    app.save_unsaved_edits();
    app.save_window();
    let sink = app.persistence.clone();
    std::thread::spawn(move || {
        if let Some(sink) = sink {
            sink.flush();
        }
        shutdown_kept_session();
        cleanup.finish();
    });
}

/// Resolves the canonical local library directory (`$HOME/.inkling` by default).
#[must_use]
pub fn resolve_library_dir(override_dir: Option<PathBuf>) -> PathBuf {
    override_dir.unwrap_or_else(inkling_core::default_library_dir)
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
            window: None,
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
    let connector = populate_desktop_settings(&mut app, &lib_dir, &host, args.library.as_deref());
    let login = login::for_library(args.library.is_none(), &mut app.settings);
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
    let sink = LiveDesktopSink::new(
        SqlitePersistenceSink::new(host.state.db.clone(), runtime.handle()),
        host.state.db.clone(),
        LibraryPaths::new(&lib_dir),
        Arc::clone(&host.state.updater),
        Arc::clone(&host.state.extension),
        runtime.handle().clone(),
        host.state.clone(),
        feed_sender.clone(),
        Arc::clone(&no_overlay),
        Arc::clone(&host.state.embedder),
    )
    .with_login_switch(login)
    .with_connector(connector);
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
    app.settings.last_import = sink.last_link_import();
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

    let window = app.settings.window;
    stage_initial_app(app);
    Ok(LiveDesktopSession {
        runtime,
        host: Some(host),
        no_overlay,
        window,
    })
}

/// Puts the AI app config in Settings, and offers one-press connecting for the person's
/// own library. A scratch run must never leave itself in another app's settings.
fn offer_ai_apps(
    settings: &mut SettingsState,
    named_library: Option<&Path>,
) -> Option<Arc<ai_apps::Connector>> {
    let launch = agent::this_launch(named_library)?;
    settings.mcp_config = agent::mcp_config(&launch);
    let own = named_library.is_none().then_some(launch)?;
    let connector = Arc::new(ai_apps::Connector::for_this_computer(own)?);
    settings.ai_apps = Some(AiApps {
        connected: connector.connected(),
        command: None,
    });
    Some(connector)
}

fn populate_desktop_settings(
    app: &mut InklingApp,
    lib_dir: &Path,
    host: &RunningDesktopHost,
    named_library: Option<&Path>,
) -> Option<Arc<ai_apps::Connector>> {
    app.pictures.set_library(lib_dir.to_path_buf());
    app.settings.library_path_display = lib_dir.display().to_string();
    app.settings.log_file = Some(LibraryPaths::new(lib_dir).logs_dir().join(LOG_FILE));
    app.settings.receiver_port = host.receiver_addr.map_or(0, |addr| addr.port());
    app.settings.extension_connected = host.state.extension.is_connected();
    app.settings.pairing_token_preview = mask_token(&host.info.pairing_token);
    app.settings
        .mcp_endpoint
        .clone_from(&host.info.mcp_http_url);
    app.settings.database_size_label = format_db_size(&LibraryPaths::new(lib_dir).database());
    offer_ai_apps(&mut app.settings, named_library)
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
