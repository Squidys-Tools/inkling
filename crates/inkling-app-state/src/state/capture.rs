//! Form states for Quick Capture (Note, Quote, URL, Bookmarks Import) and New Space dialog.

use inkling_protocol::{ItemKind, SpaceColor, SpaceKind};
use rune::TextEdit;

/// Text-edit buffers owned by the Capture modal.
#[derive(Debug)]
pub struct CaptureForm {
    pub note_title: TextEdit,
    pub note_body: TextEdit,
    pub quote_text: TextEdit,
    pub quote_attribution: TextEdit,
    pub quote_source_url: TextEdit,
    pub url_input: TextEdit,
    pub url_title: TextEdit,
    pub import_urls: TextEdit,
    pub validation_error: Option<String>,
}

impl Default for CaptureForm {
    fn default() -> Self {
        Self {
            note_title: TextEdit::new(""),
            note_body: TextEdit::new(""),
            quote_text: TextEdit::new(""),
            quote_attribution: TextEdit::new(""),
            quote_source_url: TextEdit::new(""),
            url_input: TextEdit::new(""),
            url_title: TextEdit::new(""),
            import_urls: TextEdit::new(""),
            validation_error: None,
        }
    }
}

impl CaptureForm {
    /// Clears all capture inputs and validation messages.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// What a Space is called on screen: a Regular Space is a Pile, filled by hand,
/// and a Smart Space is a Trail, a saved search. Code and stored data keep "Space".
#[must_use]
pub const fn kind_name(kind: SpaceKind) -> &'static str {
    match kind {
        SpaceKind::Smart => "Trail",
        SpaceKind::Regular => "Pile",
    }
}

/// Form state for creating a new Regular or Smart Space.
#[derive(Debug)]
pub struct NewSpaceForm {
    pub name: TextEdit,
    pub color: SpaceColor,
    pub kind: SpaceKind,
    pub smart_text: TextEdit,
    pub smart_kind: Option<ItemKind>,
    pub validation_error: Option<String>,
}

impl Default for NewSpaceForm {
    fn default() -> Self {
        Self {
            name: TextEdit::new(""),
            color: SpaceColor::Orange,
            kind: SpaceKind::Regular,
            smart_text: TextEdit::new(""),
            smart_kind: None,
            validation_error: None,
        }
    }
}

impl NewSpaceForm {
    /// Resets the New Space dialog to clean defaults.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
