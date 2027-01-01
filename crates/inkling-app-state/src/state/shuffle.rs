//! Shuffle: a short random run through what was saved.

use inkling_protocol::LibraryCard;
use uuid::Uuid;

use super::{InklingApp, Route};

/// The most items one run draws.
pub const RUN_LENGTH: usize = 20;

/// The run on screen. Where it is up to is [`super::LibraryStore::shuffle_index`], and one
/// past the last card is the closing card.
#[derive(Debug, Clone, Default)]
pub struct ShuffleRun {
    pub ids: Vec<String>,
    /// The Pile or Trail the run draws from; the whole library when `None`.
    pub space: Option<String>,
    /// Where Done goes back to.
    pub from: Route,
}

impl InklingApp {
    /// Starts a run over one Pile or Trail, or over the library, and shows it.
    pub fn start_shuffle(&mut self, space: Option<String>) {
        self.navigate(Route::Shuffle);
        self.draw_shuffle(space);
    }

    /// Draws up to [`RUN_LENGTH`] items at random, each once, leaving out the Trash.
    pub(super) fn draw_shuffle(&mut self, space: Option<String>) {
        let scope = space.as_deref().and_then(|id| self.library.space_by_id(id));
        let mut ids: Vec<String> = self
            .library
            .cards
            .iter()
            .filter(|card| !card.archived)
            .filter(|card| scope.is_none_or(|scope| self.library.card_in_space(card, scope)))
            .map(|card| card.id.clone())
            .collect();
        // A new random key for each is a fair shuffle.
        ids.sort_by_cached_key(|_| Uuid::new_v4());
        ids.truncate(RUN_LENGTH);
        self.shuffle.ids = ids;
        self.shuffle.space = space;
        self.library.shuffle_index = 0;
        self.pile_picker_open = false;
    }

    /// The card the run is on; `None` on its closing card.
    #[must_use]
    pub fn shuffle_card(&self) -> Option<&LibraryCard> {
        let id = self.shuffle.ids.get(self.library.shuffle_index)?;
        self.library.card_by_id(id)
    }

    /// Goes `delta` cards along the run, as far as its closing card.
    pub fn step_shuffle(&mut self, delta: isize) {
        self.library.shuffle_index = self
            .library
            .shuffle_index
            .saturating_add_signed(delta)
            .min(self.shuffle.ids.len());
        self.pile_picker_open = false;
    }

    /// Moves the card on screen to the Trash and goes on. The notice's Undo brings it back.
    pub fn trash_shuffle_card(&mut self) {
        let Some(id) = self
            .shuffle_card()
            .filter(|card| !card.archived)
            .map(|card| card.id.clone())
        else {
            return;
        };
        self.set_item_archived(&id, true);
        self.step_shuffle(1);
    }

    /// Ends the run and goes back to where it was started.
    pub fn finish_shuffle(&mut self) {
        let back = self.shuffle.from.clone();
        self.navigate(back);
    }
}
