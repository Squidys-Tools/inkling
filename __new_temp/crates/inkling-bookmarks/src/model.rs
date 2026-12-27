use serde::{Deserialize, Serialize};

/// One link extracted from an external bookmark or read-it-later export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedBookmark {
    pub url: String,
    pub title: Option<String>,
    pub saved_at_ms: Option<i64>,
    pub tags: Vec<String>,
    pub folder: Vec<String>,
    pub note: Option<String>,
}

/// Detected source application or export format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BookmarkSource {
    NetscapeBookmarks,
    Pocket,
    Raindrop,
    Instapaper,
    Readwise,
    Csv,
    Markdown,
    PlainText,
}

impl BookmarkSource {
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::NetscapeBookmarks => "Browser Bookmarks",
            Self::Pocket => "Pocket",
            Self::Raindrop => "Raindrop",
            Self::Instapaper => "Instapaper",
            Self::Readwise => "Readwise",
            Self::Csv => "CSV",
            Self::Markdown => "Markdown",
            Self::PlainText => "Links",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedExport {
    pub source: BookmarkSource,
    pub links: Vec<ParsedBookmark>,
}
