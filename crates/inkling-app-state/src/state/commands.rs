//! Command Palette / `>` Search Command Mode definitions and execution.

use inkling_rune_kit::InklingThemeMode;
use rune::TextEdit;

use super::{CaptureTab, DeleteTarget, InklingApp, ModalKind, Route, SettingsTab};

/// Executable desktop command surfaced when typing `>` in Search or pressing `Cmd+Shift+P`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandId {
    NewUntitledNote,
    NewNote,
    NewQuote,
    SaveWebLink,
    ImportBookmarks,
    NewSpace,
    OpenEverything,
    OpenShuffle,
    OpenTrash,
    ToggleSidebar,
    ToggleInspector,
    ThemeDark,
    ThemeLight,
    ThemeDarkHc,
    ThemeLightHc,
    OpenSettings,
    OpenShortcuts,
    ExportBackup,
    EmptyTrash,
    RemoveSamples,
}

/// Display entry for a command palette action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandEntry {
    pub id: CommandId,
    pub label: &'static str,
    pub category: &'static str,
    pub shortcut: Option<&'static str>,
}

/// All desktop commands available in `>` command mode.
pub const ALL_COMMANDS: &[CommandEntry] = &[
    CommandEntry {
        id: CommandId::NewUntitledNote,
        label: "New untitled note",
        category: "Capture",
        shortcut: Some("cmd+shift+n"),
    },
    CommandEntry {
        id: CommandId::NewNote,
        label: "Quick capture note",
        category: "Capture",
        shortcut: Some("cmd+n"),
    },
    CommandEntry {
        id: CommandId::NewQuote,
        label: "Capture quote",
        category: "Capture",
        shortcut: Some("cmd+shift+q"),
    },
    CommandEntry {
        id: CommandId::SaveWebLink,
        label: "Save web link",
        category: "Capture",
        shortcut: Some("cmd+l"),
    },
    CommandEntry {
        id: CommandId::ImportBookmarks,
        label: "Import bookmarks (HTML / CSV / Markdown)",
        category: "Capture",
        shortcut: None,
    },
    CommandEntry {
        id: CommandId::NewSpace,
        label: "Create new Pile or Trail",
        category: "Piles",
        shortcut: None,
    },
    CommandEntry {
        id: CommandId::OpenEverything,
        label: "Go to Everything",
        category: "Navigate",
        shortcut: Some("cmd+1"),
    },
    CommandEntry {
        id: CommandId::OpenShuffle,
        label: "Go to Shuffle",
        category: "Navigate",
        shortcut: Some("cmd+2"),
    },
    CommandEntry {
        id: CommandId::OpenTrash,
        label: "Go to Trash",
        category: "Navigate",
        shortcut: Some("cmd+9"),
    },
    CommandEntry {
        id: CommandId::ToggleSidebar,
        label: "Toggle sidebar",
        category: "View",
        shortcut: Some("cmd+shift+b"),
    },
    CommandEntry {
        id: CommandId::ToggleInspector,
        label: "Toggle inspector",
        category: "View",
        shortcut: Some("cmd+alt+i"),
    },
    CommandEntry {
        id: CommandId::ThemeDark,
        label: "Theme: Dark",
        category: "Appearance",
        shortcut: None,
    },
    CommandEntry {
        id: CommandId::ThemeLight,
        label: "Theme: Light",
        category: "Appearance",
        shortcut: None,
    },
    CommandEntry {
        id: CommandId::ThemeDarkHc,
        label: "Theme: Dark (High Contrast)",
        category: "Appearance",
        shortcut: None,
    },
    CommandEntry {
        id: CommandId::ThemeLightHc,
        label: "Theme: Light (High Contrast)",
        category: "Appearance",
        shortcut: None,
    },
    CommandEntry {
        id: CommandId::OpenSettings,
        label: "Open Settings",
        category: "App",
        shortcut: Some("cmd+,"),
    },
    CommandEntry {
        id: CommandId::OpenShortcuts,
        label: "Keyboard shortcuts",
        category: "App",
        shortcut: Some("cmd+/"),
    },
    CommandEntry {
        id: CommandId::ExportBackup,
        label: "Export library backup",
        category: "Library",
        shortcut: None,
    },
    CommandEntry {
        id: CommandId::EmptyTrash,
        label: "Empty Trash",
        category: "Library",
        shortcut: None,
    },
    CommandEntry {
        id: CommandId::RemoveSamples,
        label: "Remove sample items",
        category: "Library",
        shortcut: None,
    },
];

/// Returns commands matching the filter string after a leading `>`.
#[must_use]
pub fn matching_commands(raw_search: &str) -> Vec<CommandEntry> {
    let Some(rest) = raw_search.trim_start().strip_prefix('>') else {
        return Vec::new();
    };
    let filter = rest.trim().to_ascii_lowercase();
    ALL_COMMANDS
        .iter()
        .copied()
        .filter(|cmd| {
            filter.is_empty()
                || cmd.label.to_ascii_lowercase().contains(&filter)
                || cmd.category.to_ascii_lowercase().contains(&filter)
        })
        .take(8)
        .collect()
}

impl InklingApp {
    /// Opens `>` Command Mode in the search bar (`Cmd+Shift+P`).
    pub fn open_command_mode(&mut self) {
        self.focus_search();
        self.search = TextEdit::new("> ");
    }

    /// Executes a command palette action and clears the command query.
    pub fn execute_command(&mut self, id: CommandId) {
        self.search = TextEdit::new("");
        self.search_focused = false;
        match id {
            CommandId::NewUntitledNote => self.create_untitled_note_and_open(),
            CommandId::NewNote => self.open_capture(CaptureTab::Note),
            CommandId::NewQuote => self.open_capture(CaptureTab::Quote),
            CommandId::SaveWebLink => self.open_capture(CaptureTab::Url),
            CommandId::ImportBookmarks => self.open_capture(CaptureTab::Import),
            CommandId::NewSpace => self.open_new_space(),
            CommandId::OpenEverything => self.navigate(Route::Everything),
            CommandId::OpenShuffle => self.navigate(Route::Shuffle),
            CommandId::OpenTrash => self.navigate(Route::Trash),
            CommandId::ToggleSidebar => self.sidebar.toggle(),
            CommandId::ToggleInspector => self.inspector.toggle(),
            CommandId::ThemeDark => self.set_theme(InklingThemeMode::Dark),
            CommandId::ThemeLight => self.set_theme(InklingThemeMode::Light),
            CommandId::ThemeDarkHc => self.set_theme(InklingThemeMode::DarkHighContrast),
            CommandId::ThemeLightHc => self.set_theme(InklingThemeMode::LightHighContrast),
            CommandId::OpenSettings => self.open_settings(SettingsTab::General),
            CommandId::OpenShortcuts => self.open_modal(ModalKind::Shortcuts),
            // The page with Export; the shell asks where to save.
            CommandId::ExportBackup => self.open_settings(SettingsTab::Library),
            CommandId::EmptyTrash => self.ask_to_delete(DeleteTarget::Trash),
            CommandId::RemoveSamples => self.remove_sample_items(),
        }
    }
}
