//! The AI apps that Settings can connect to the library in one press.

use super::InklingApp;

/// An AI app inkling knows how to add itself to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiApp {
    Claude,
    ClaudeCode,
    Codex,
    Antigravity,
    Grok,
    Cursor,
    VsCode,
    LmStudio,
}

impl AiApp {
    pub const ALL: [Self; 8] = [
        Self::Claude,
        Self::ClaudeCode,
        Self::Codex,
        Self::Antigravity,
        Self::Grok,
        Self::Cursor,
        Self::VsCode,
        Self::LmStudio,
    ];

    /// The name the app goes by.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "ChatGPT and Codex",
            Self::Antigravity => "Antigravity",
            Self::Grok => "Grok Build",
            Self::Cursor => "Cursor",
            Self::VsCode => "VS Code",
            Self::LmStudio => "LM Studio",
        }
    }

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::ClaudeCode => "claude-code",
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
            Self::Grok => "grok",
            Self::Cursor => "cursor",
            Self::VsCode => "vscode",
            Self::LmStudio => "lmstudio",
        }
    }
}

/// Which AI apps have inkling now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AiApps {
    pub connected: Vec<AiApp>,
    /// A command for the person to run, when an app could not be changed for them.
    pub command: Option<String>,
}

impl InklingApp {
    /// Adds inkling to `app`, or takes it out. What happened arrives through the feed.
    pub fn set_ai_app(&mut self, app: AiApp, on: bool) {
        self.settings.removing_ai = None;
        if let Some(apps) = self.settings.ai_apps.as_mut() {
            apps.command = None;
        }
        if let Some(sink) = &self.persistence {
            sink.set_ai_app(app, on);
        }
    }
}
