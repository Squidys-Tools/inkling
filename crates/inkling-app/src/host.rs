//! Embedded desktop backend bootstrap for the native Rune client.
//!
//! Starts Inkling's in-process SQLite library, `ConnectRPC` + `/mcp` loopback server,
//! multi-lane background jobs, and scheduled updater off the Rune render thread, then
//! bridges UI mutations directly through [`LiveDesktopSink`].

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};

use clap::Parser;
use inkling_app_state::backend::{
    PersistenceSink, SqlitePersistenceSink, apply_saved_preferences, snapshot_from_db,
};
use inkling_app_state::state::{BackendFeed, FeedSender};
use inkling_app_state::{InklingApp, LibraryStore, UpdateChannel};
use inkling_core::{LibraryPaths, now_millis};
use inkling_db::LibraryDb;
use inkling_desktop::{DesktopConfig, DesktopError, RunningDesktopHost};
use inkling_protocol::{CAPTURE_RECEIVER_PORTS, LibraryCard, Space, SpaceColor, SpaceQuery};
use inkling_server::extension::ExtensionAccess;
use inkling_server::state::AppState;
use inkling_updater::{UpdateChannel as UpdaterChannel, UpdateController, UpdatePhase};
use rune::AppHandle;

use crate::live;
use crate::screen::{self, RuneScreenHost};

static PENDING_INIT: OnceLock<Mutex<Option<InklingApp>>> = OnceLock::new();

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

    /// Ports the browser extension looks on; only tests change them.
    #[arg(skip = CAPTURE_RECEIVER_PORTS.to_vec())]
    pub receiver_ports: Vec<u16>,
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
            no_overlay: Arc::default(),
        });
    }

    let lib_dir = resolve_library_dir(args.library.clone());
    let mut cfg = DesktopConfig::for_library(lib_dir.clone());
    cfg.bind_addr = SocketAddr::from(([127, 0, 0, 1], args.port));
    cfg.receiver_ports.clone_from(&args.receiver_ports);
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

    let (feed_sender, feed) = BackendFeed::channel();
    let no_overlay = Arc::new(AtomicBool::new(false));
    let sink = LiveDesktopSink {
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
    app.set_persistence(Arc::new(sink));
    app.feed = Some(feed);
    runtime.spawn(live::follow_library(
        host.state.db.clone(),
        changes,
        feed_sender.clone(),
    ));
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
}

impl PersistenceSink for LiveDesktopSink {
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
    use inkling_app_state::Route;
    use inkling_core::now_millis;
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
}
