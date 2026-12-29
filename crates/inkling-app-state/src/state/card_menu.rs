//! The menu a right-click on a card opens, and what it does to the cards it was opened on.

use rune::PointerPress;

use super::app::{InklingApp, ToastNotice};

/// An open card menu: the cards it acts on, and where it was asked for.
#[derive(Debug, Clone)]
pub struct CardMenu {
    pub ids: Vec<String>,
    pub at: PointerPress,
}

impl InklingApp {
    /// Opens the menu on a card. On one of several selected cards it acts on all of them.
    pub fn open_card_menu(&mut self, id: &str, at: PointerPress) {
        let ids = self.acting_ids(id);
        self.card_menu = Some(CardMenu { ids, at });
    }

    /// Moves these items to the Trash, or brings them back.
    pub fn set_items_archived(&mut self, ids: &[String], archived: bool) {
        for id in ids {
            self.set_item_archived(id, archived);
            self.library.selected_ids.remove(id);
        }
        if ids.len() > 1 {
            let count = ids.len();
            self.toast = Some(ToastNotice::info(if archived {
                format!("Moved {count} items to Trash.")
            } else {
                format!("Restored {count} items to library.")
            }));
        }
    }
}

/// An open sidebar menu: the Pile or Trail it acts on, and where it was asked for.
#[derive(Debug, Clone)]
pub struct SpaceMenu {
    pub id: String,
    pub at: PointerPress,
}
