//! Filing cards into Piles, and putting Piles and Trails in order.

use inkling_protocol::{Space, SpaceKind};

use super::app::{InklingApp, Refile, ToastNotice};

/// Cards being dragged: one, or the whole selection.
#[derive(Debug, Clone)]
pub struct CardDrag(pub Vec<String>);

/// A Pile or Trail being dragged to a new place in the sidebar.
#[derive(Debug, Clone)]
pub struct SpaceDrag {
    pub id: String,
    pub kind: SpaceKind,
}

impl InklingApp {
    /// The cards an action on this one applies to: all the selected ones if it is one of them.
    #[must_use]
    pub fn acting_ids(&self, id: &str) -> Vec<String> {
        let selected = &self.library.selected_ids;
        if selected.contains(id) && selected.len() > 1 {
            self.library
                .cards
                .iter()
                .filter(|card| selected.contains(&card.id))
                .map(|card| card.id.clone())
                .collect()
        } else {
            vec![id.to_owned()]
        }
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
        self.set_in_pile(pile, ids, !remove);
    }

    /// Puts these items in the Pile. The ones already in it stay there.
    pub fn add_to_pile(&mut self, pile: &str, ids: &[String]) {
        self.set_in_pile(pile, ids, true);
    }

    /// Takes these items out of the Pile.
    pub fn remove_from_pile(&mut self, pile: &str, ids: &[String]) {
        self.set_in_pile(pile, ids, false);
    }

    /// Takes these items out of a Trail, which its search would otherwise keep showing.
    pub fn remove_from_trail(&mut self, trail: &str, ids: &[String]) {
        self.set_in_pile(trail, ids, false);
    }

    /// Lets the Trail show these items again.
    pub fn allow_in_trail(&mut self, trail: &str, ids: &[String]) {
        self.set_in_pile(trail, ids, true);
    }

    fn set_in_trail(&mut self, trail: &str, id: &str, member: bool) {
        let excluded = self
            .library
            .trail_exclusions
            .entry(trail.to_owned())
            .or_default();
        if member {
            excluded.remove(id);
        } else {
            excluded.insert(id.to_owned());
        }
        if let Some(ref sink) = self.persistence {
            sink.set_space_membership(trail, id, member);
        }
    }

    /// Reverses the filing the notice tells of, and only that.
    pub fn undo_filing(&mut self) {
        let Some(refile) = self.toast.take().and_then(|toast| toast.refile) else {
            return;
        };
        self.set_in_pile(&refile.pile, &refile.ids, !refile.added);
        if let Some(toast) = &mut self.toast {
            toast.action_label = None;
            toast.refile = None;
        }
    }

    fn set_in_pile(&mut self, pile: &str, ids: &[String], member: bool) {
        let trail = self
            .library
            .space_by_id(pile)
            .is_some_and(|space| space.kind == SpaceKind::Smart);
        let mut changed = Vec::new();
        for id in ids {
            let is_member = if trail {
                !self.library.excluded_from(pile, id)
            } else {
                self.library
                    .space_members
                    .get(pile)
                    .is_some_and(|members| members.contains(id))
            };
            if is_member != member {
                if trail {
                    self.set_in_trail(pile, id, member);
                } else {
                    self.toggle_item_space(pile, id);
                }
                changed.push(id.clone());
            }
        }
        // What was let back in is found again by the Trail's search.
        if trail && member && !changed.is_empty() {
            self.request_trail(pile);
        }
        self.drop_hidden_picks();
        if let Some(name) = self.library.space_by_id(pile).map(|s| s.name.clone()) {
            let message = if member {
                format!("Added to {name}")
            } else {
                format!("Removed from {name}")
            };
            self.toast = Some(if changed.is_empty() {
                ToastNotice::info(message)
            } else {
                ToastNotice::with_undo_filing(
                    message,
                    Refile {
                        pile: pile.to_owned(),
                        ids: changed,
                        added: member,
                    },
                )
            });
        }
    }

    /// The Pile or Trail `steps` places above (negative) or below `id` among its own kind.
    #[must_use]
    pub fn space_neighbor(&self, id: &str, steps: isize) -> Option<&Space> {
        let kind = self.library.space_by_id(id)?.kind;
        let mut same = self.library.spaces.iter().filter(|s| s.kind == kind);
        let index = same.clone().position(|s| s.id == id)?;
        same.nth(index.checked_add_signed(steps)?)
    }

    /// Moves a Pile or Trail one place up (`-1`) or down (`1`).
    pub fn step_space(&mut self, id: &str, steps: isize) {
        if let Some(onto) = self.space_neighbor(id, steps).map(|s| s.id.clone()) {
            self.move_space(id, &onto);
        }
    }

    /// Moves a Pile or Trail to where `onto`, one of the same kind, is now.
    pub fn move_space(&mut self, id: &str, onto: &str) {
        let spaces = &mut self.library.spaces;
        let place = |wanted: &str| spaces.iter().position(|s| s.id == wanted);
        let (Some(from), Some(to)) = (place(id), place(onto)) else {
            return;
        };
        if from == to || spaces[from].kind != spaces[to].kind {
            return;
        }
        let space = spaces.remove(from);
        spaces.insert(to, space);
        if let Some(ref sink) = self.persistence {
            let order: Vec<String> = self.library.spaces.iter().map(|s| s.id.clone()).collect();
            sink.reorder_spaces(&order);
        }
    }
}
