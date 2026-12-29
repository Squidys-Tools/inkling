//! Embedded desktop backend bootstrap for the native Rune client.
//!
//! Starts Inkling's in-process SQLite library, `ConnectRPC` + `/mcp` loopback server,
//! multi-lane background jobs, and scheduled updater off the Rune render thread, then
//! bridges UI mutations directly through [`LiveDesktopSink`].

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use clap::Parser;
use inkling_app_state::backend::{
    PersistenceSink, SqlitePersistenceSink, load_saved_theme, snapshot_from_db,
};
use inkling_app_state::{InklingApp, LibraryStore, UpdateChannel};
use inkling_core::{LibraryPaths, now_millis};
use inkling_db::LibraryDb;
use inkling_desktop::{DesktopConfig, DesktopError, RunningDesktopHost};
use inkling_protocol::{LibraryCard, Space, SpaceColor, SpaceQuery};
use inkling_updater::{UpdateChannel as UpdaterChannel, UpdateController, UpdatePhase};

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

    let (store, saved_theme, agent_read, agent_save) = runtime.block_on(async {
        // The cards are read once, so an earlier library has to be in first.
        host.earlier_library_brought_over().await;
        let store = snapshot_from_db(&host.state.db).await.unwrap_or_default();
        let theme = load_saved_theme(&host.state.db).await;
        let read = host
            .state
            .db
            .get_setting("agent_access_read")
            .await
            .ok()
            .flatten()
            .map(|v| v != "false");
        let save = host
            .state
            .db
            .get_setting("agent_access_save")
            .await
            .ok()
            .flatten()
            .map(|v| v == "true");
        (store, theme, read, save)
    });

    let mut app = InklingApp::new_empty();
    app.library = store;
    if let Some(theme) = saved_theme {
        app.settings.theme = theme;
    }
    if let Some(read) = agent_read {
        app.settings.agent_read_enabled = read;
    }
    if let Some(save) = agent_save {
        app.settings.agent_save_enabled = save;
    }
    app.settings.library_path_display = lib_dir.display().to_string();
    app.settings.receiver_port = host.bound_addr.port();
    app.settings.extension_connected = true;
    app.settings.pairing_token_preview = mask_token(&host.info.pairing_token);
    app.settings
        .mcp_endpoint
        .clone_from(&host.info.mcp_http_url);
    app.settings.database_size_label = format_db_size(&LibraryPaths::new(&lib_dir).database());

    let sink = LiveDesktopSink {
        inner: SqlitePersistenceSink::new(host.state.db.clone(), runtime.handle().clone()),
        db: host.state.db.clone(),
        paths: LibraryPaths::new(&lib_dir),
        updater: Arc::clone(&host.state.updater),
        handle: runtime.handle().clone(),
    };
    app.settings.last_backup_label = sink.last_backup();
    app.set_persistence(Arc::new(sink));

    stage_initial_app(app);
    Ok(LiveDesktopSession {
        runtime,
        host: Some(host),
    })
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
}
