//! The menu a right-click on a card opens, and what it does to the cards it was opened on.

use inkling_protocol::{ItemKind, LibraryCard};
use rune::{DragItem, Image, PointerPress};

use super::app::{InklingApp, ToastNotice};

/// An open card menu: the cards it acts on, and where it was asked for.
#[derive(Debug, Clone)]
pub struct CardMenu {
    pub ids: Vec<String>,
    pub at: PointerPress,
    /// The picture of the one card, ready to be copied.
    pub picture: Option<Image>,
}

/// Whether the file an item keeps is the thing itself, rather than a copy of its page.
fn is_a_file(card: &LibraryCard) -> bool {
    matches!(
        ItemKind::parse_or_default(&card.kind),
        ItemKind::Image | ItemKind::Pdf | ItemKind::Video | ItemKind::Book | ItemKind::File
    )
}

impl InklingApp {
    /// Opens the menu on a card. On one of several selected cards it acts on all of them.
    pub fn open_card_menu(&mut self, id: &str, at: PointerPress) {
        let ids = self.acting_ids(id);
        let picture = match ids.as_slice() {
            [only] => self
                .library
                .card_by_id(only)
                .filter(|card| ItemKind::parse_or_default(&card.kind) == ItemKind::Image)
                .and_then(|card| card.local_asset_path.as_deref())
                .and_then(|path| self.pictures.whole(path)),
            _ => None,
        };
        self.card_menu = Some(CardMenu { ids, at, picture });
    }

    /// What a card carries when it is dragged out of the window: the files of the
    /// cards, or else the first one's link.
    #[must_use]
    pub fn drag_out_item(&self, id: &str) -> Option<DragItem> {
        let ids = self.acting_ids(id);
        let cards: Vec<&LibraryCard> = ids
            .iter()
            .filter_map(|id| self.library.card_by_id(id))
            .collect();
        let files: Vec<_> = cards
            .iter()
            .filter(|card| is_a_file(card))
            .filter_map(|card| self.pictures.file(card.local_asset_path.as_deref()?))
            .collect();
        if !files.is_empty() {
            return Some(files.into_iter().fold(DragItem::new(), DragItem::file));
        }
        cards
            .iter()
            .filter_map(|card| card.source_url.as_deref())
            .find(|url| url.starts_with("http://") || url.starts_with("https://"))
            .map(|url| DragItem::new().url(url))
    }

    /// Brings back what the notice says was just moved to the Trash.
    pub fn undo_trash(&mut self) {
        let ids = self.toast.take().map(|toast| toast.restorable);
        self.set_items_archived(&ids.unwrap_or_default(), false);
    }

    /// Moves these items to the Trash, or brings them back.
    pub fn set_items_archived(&mut self, ids: &[String], archived: bool) {
        for id in ids {
            self.set_item_archived(id, archived);
            self.library.selected_ids.remove(id);
        }
        if ids.len() > 1 {
            let count = ids.len();
            self.toast = Some(if archived {
                ToastNotice::with_undo_trash(format!("Moved {count} items to Trash."), ids.to_vec())
            } else {
                ToastNotice::info(format!("Restored {count} items to library."))
            });
        }
    }
}

/// An open sidebar menu: the Pile or Trail it acts on, and where it was asked for.
#[derive(Debug, Clone)]
pub struct SpaceMenu {
    pub id: String,
    pub at: PointerPress,
}
