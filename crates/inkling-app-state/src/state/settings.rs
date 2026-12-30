//! Application settings, update status, and BOM metadata state.

use inkling_protocol::LastLinkImport;
use inkling_rune_kit::InklingThemeMode;

/// Preferred update channel shown in Settings -> Updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpdateChannel {
    #[default]
    Stable,
    Beta,
}

impl UpdateChannel {
    /// Human-readable label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Stable => "Stable",
            Self::Beta => "Beta (Nightly)",
        }
    }
}

/// A newer version, and how far inkling has got with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateNotice {
    pub version: String,
    pub stage: UpdateStage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStage {
    Available,
    /// 100 while the finished download is being checked.
    Downloading {
        percent: u8,
    },
    /// Downloaded and verified. `failed` after an install that did not work.
    Ready {
        failed: bool,
    },
    Installing,
    /// The download failed and can be tried again.
    Failed,
}

impl UpdateNotice {
    /// What pressing the notice does, if anything.
    #[must_use]
    pub fn offer(&self) -> Option<UpdateOffer> {
        let version = self.version.clone();
        match self.stage {
            UpdateStage::Available | UpdateStage::Failed => Some(UpdateOffer::Download { version }),
            UpdateStage::Ready { .. } => Some(UpdateOffer::Install { version }),
            UpdateStage::Downloading { .. } | UpdateStage::Installing => None,
        }
    }
}

/// What can be done about a new version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateOffer {
    Download { version: String },
    Install { version: String },
}

/// Editorial reader typography preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReaderWidth {
    Narrow,
    #[default]
    Comfortable,
    Wide,
}

impl ReaderWidth {
    /// Maximum readable measure in logical points.
    #[must_use]
    pub const fn max_width(self) -> f32 {
        match self {
            Self::Narrow => 560.0,
            Self::Comfortable => 680.0,
            Self::Wide => 820.0,
        }
    }

    /// Display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Narrow => "Narrow",
            Self::Comfortable => "Comfortable",
            Self::Wide => "Wide",
        }
    }
}

/// Snapshot of user-configurable preferences and system status.
#[derive(Debug, Clone)]
#[allow(clippy::struct_excessive_bools)]
pub struct SettingsState {
    pub theme: InklingThemeMode,
    pub reduced_motion_override: bool,
    pub launch_at_login: bool,
    pub auto_capture_screenshots: bool,
    /// Whether a browser extension has been allowed to save here.
    pub extension_connected: bool,
    pub receiver_port: u16,
    pub pairing_token_preview: String,
    pub mcp_enabled: bool,
    pub agent_read_enabled: bool,
    pub agent_save_enabled: bool,
    pub mcp_endpoint: String,
    /// What to paste into an AI app so that it can use this library.
    pub mcp_config: String,
    /// The AI apps Settings can connect, on the person's own library.
    pub ai_apps: Option<super::AiApps>,
    /// The AI app the person is being asked about removing.
    pub removing_ai: Option<super::AiApp>,
    pub update_channel: UpdateChannel,
    pub update_status: String,
    /// The new version the sidebar and the Updates tab are showing.
    pub update: Option<UpdateNotice>,
    /// A version an earlier install set out to put in place and did not.
    pub update_missed: Option<String>,
    /// Download new versions unasked and install them as inkling quits.
    pub automatic_updates: bool,
    pub library_path_display: String,
    /// The log this run is writing, once there is a library on disk.
    pub log_file: Option<std::path::PathBuf>,
    /// Closing the window leaves the app running behind a tray icon.
    pub keep_in_tray: bool,
    /// Where the window was last left.
    pub window: Option<rune::WindowPlacement>,
    /// When it last moved, while that place is still to be written.
    pub window_moved: Option<std::time::Instant>,
    pub database_size_label: String,
    /// When the library was last backed up, and how much that copy held.
    pub last_backup_label: Option<String>,
    /// The bookmark import that Undo would take back.
    pub last_import: Option<LastLinkImport>,
    pub reader_width: ReaderWidth,
    pub reader_font_size: f32,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            theme: InklingThemeMode::Dark,
            reduced_motion_override: false,
            launch_at_login: false,
            auto_capture_screenshots: false,
            extension_connected: false,
            receiver_port: inkling_protocol::CAPTURE_RECEIVER_PORTS[0],
            pairing_token_preview: "ink_local_••••••••".to_owned(),
            mcp_enabled: true,
            agent_read_enabled: false,
            agent_save_enabled: false,
            mcp_endpoint: "http://127.0.0.1:47291/mcp".to_owned(),
            mcp_config: String::new(),
            ai_apps: None,
            removing_ai: None,
            update_channel: UpdateChannel::Stable,
            update_status: format!("Up to date (v{})", env!("CARGO_PKG_VERSION")),
            update: None,
            update_missed: None,
            automatic_updates: false,
            library_path_display: "~/Library/Application Support/Inkling".to_owned(),
            log_file: None,
            keep_in_tray: false,
            window: None,
            window_moved: None,
            database_size_label: "4.2 MB · SQLite WAL + FTS5".to_owned(),
            last_backup_label: None,
            last_import: None,
            reader_width: ReaderWidth::Comfortable,
            reader_font_size: 16.0,
        }
    }
}
