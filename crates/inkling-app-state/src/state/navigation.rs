//! Top-level navigation routes, modal overlays, and tabs for Inkling.

use inkling_protocol::LastLinkImport;
/// Primary route shown in the main workspace frame.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Route {
    /// All active (non-archived) items in the library.
    #[default]
    Everything,
    /// Items belonging to a specific regular or smart Space.
    Space(String),
    /// Shuffle rediscovery deck.
    Shuffle,
    /// Archived / trashed items.
    Trash,
    /// Dedicated item detail, reader, and focus-writing view.
    Item(String),
    /// First-run welcome / onboarding experience.
    Onboarding,
}

/// Active tab inside the Settings sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Appearance,
    Library,
    Extension,
    AiMcp,
    Updates,
    OpenSource,
    About,
}

impl SettingsTab {
    /// All Settings tabs in sidebar order.
    pub const ALL: [Self; 8] = [
        Self::General,
        Self::Appearance,
        Self::Library,
        Self::Extension,
        Self::AiMcp,
        Self::Updates,
        Self::OpenSource,
        Self::About,
    ];

    /// Display title for each Settings tab.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Library => "Library",
            Self::Extension => "Extension",
            Self::AiMcp => "AI & MCP",
            Self::Updates => "Updates",
            Self::OpenSource => "Open Source",
            Self::About => "About",
        }
    }
}

/// Active tab inside the Capture / Add modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaptureTab {
    #[default]
    Note,
    Quote,
    Url,
    Import,
}

impl CaptureTab {
    /// All Capture tabs in order.
    pub const ALL: [Self; 4] = [Self::Note, Self::Quote, Self::Url, Self::Import];

    /// Display label for each capture tab.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Note => "Note",
            Self::Quote => "Quote",
            Self::Url => "Web Link",
            Self::Import => "Import",
        }
    }
}

/// Active modal overlay above the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModalKind {
    /// Full Settings sheet on the chosen tab.
    Settings(SettingsTab),
    /// Quick Capture / Add modal.
    Capture(CaptureTab),
    /// Create or edit a Space dialog.
    NewSpace,
    /// Quick preview of an item card without leaving the grid.
    QuickPreview(String),
    /// Native About Inkling panel.
    About,
    /// Keyboard Shortcuts reference panel.
    Shortcuts,
    /// Asks before something is deleted for good.
    ConfirmDelete(DeleteTarget),
    /// Asks before the links of a chosen file are saved.
    ConfirmImport,
    /// Asks before the last import is taken back.
    ConfirmUndoImport(LastLinkImport),
}

/// What a permanent delete would remove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteTarget {
    /// One item.
    Item(String),
    /// Everything in the Trash.
    Trash,
}
