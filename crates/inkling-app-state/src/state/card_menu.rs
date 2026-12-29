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
        let selected = &self.library.selected_ids;
        let ids = if selected.contains(id) && selected.len() > 1 {
            self.library
                .cards
                .iter()
                .filter(|card| selected.contains(&card.id))
                .map(|card| card.id.clone())
                .collect()
        } else {
            vec![id.to_owned()]
        };
        self.card_menu = Some(CardMenu { ids, at });
    }

    /// Whether every one of these items is in the Pile.
    #[must_use]
    pub fn all_in_pile(&self, pile: &str, ids: &[String]) -> bool {
        self.library
            .space_members
            .get(pile)
            .is_some_and(|members| ids.iter().all(|id| members.contains(id)))
    }

    /// Puts all of these items in the Pile, or takes them all out if they are already there.
    pub fn file_in_pile(&mut self, pile: &str, ids: &[String]) {
        let remove = self.all_in_pile(pile, ids);
        for id in ids {
            let member = self
                .library
                .space_members
                .get(pile)
                .is_some_and(|members| members.contains(id));
            if member == remove {
                self.toggle_item_space(pile, id);
            }
        }
        if let Some(name) = self.library.space_by_id(pile).map(|s| s.name.clone()) {
            self.toast = Some(ToastNotice::info(if remove {
                format!("Removed from {name}")
            } else {
                format!("Added to {name}")
            }));
        }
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
