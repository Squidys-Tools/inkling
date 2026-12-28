//! Library mutations: archiving, trash emptying, detail saving, Space membership,
//! Shuffle stepping, and Blot mascot expression reconciliation.

use inkling_mascot_wasm::figure::{FigureExpressionId, FigureStateId};
use inkling_protocol::ItemKind;
use rune::TextEdit;

use super::{InklingApp, Route, ToastNotice, now_epoch_ms};

impl InklingApp {
    /// Moves all selected cards to Trash (or restores them when in Trash).
    pub fn archive_or_restore_selected(&mut self, archived: bool) {
        let ids: Vec<String> = self.library.selected_ids.iter().cloned().collect();
        if ids.is_empty() {
            return;
        }
        for id in &ids {
            if let Some(card) = self.library.cards.iter_mut().find(|c| &c.id == id) {
                card.archived = archived;
            }
            if let Some(ref sink) = self.persistence {
                sink.set_archived(id, archived);
            }
        }
        let verb = if archived {
            "Moved to Trash"
        } else {
            "Restored"
        };
        self.toast = Some(ToastNotice {
            message: format!("{verb}: {} item(s)", ids.len()),
            is_error: false,
        });
        self.library.selected_ids.clear();
    }

    /// Archives or restores a single item by id.
    pub fn set_item_archived(&mut self, id: &str, archived: bool) {
        if let Some(card) = self.library.cards.iter_mut().find(|c| c.id == id) {
            card.archived = archived;
        }
        if let Some(ref sink) = self.persistence {
            sink.set_archived(id, archived);
        }
        self.toast = Some(ToastNotice {
            message: if archived {
                "Moved item to Trash.".to_owned()
            } else {
                "Restored item to library.".to_owned()
            },
            is_error: false,
        });
        if archived && self.route == Route::Item(id.to_owned()) {
            self.close_item();
        }
    }

    /// Permanently deletes all trashed items.
    pub fn empty_trash(&mut self) {
        let removed_ids: Vec<String> = self
            .library
            .cards
            .iter()
            .filter(|c| c.archived)
            .map(|c| c.id.clone())
            .collect();
        if removed_ids.is_empty() {
            return;
        }
        self.library.cards.retain(|c| !c.archived);
        for id in &removed_ids {
            self.library.bodies.remove(id);
            self.library.articles.remove(id);
            for members in self.library.space_members.values_mut() {
                members.remove(id);
            }
        }
        if let Some(ref sink) = self.persistence {
            sink.empty_trash();
        }
        self.toast = Some(ToastNotice {
            message: format!("Permanently deleted {} item(s).", removed_ids.len()),
            is_error: false,
        });
    }

    /// Saves edits from the active item detail buffers back into the library and persistence sink.
    pub fn save_active_detail(&mut self) {
        let Route::Item(ref id) = self.route else {
            return;
        };
        let id = id.clone();
        let title = self.detail_title.text.trim().to_owned();
        let body = self.detail_body.text.clone();
        let note = self.detail_note.text.clone();
        if let Some(card) = self.library.cards.iter_mut().find(|c| c.id == id) {
            card.title = if title.is_empty() {
                None
            } else {
                Some(title.clone())
            };
            if ItemKind::parse_or_default(&card.kind) == ItemKind::Note {
                let preview = body
                    .lines()
                    .find(|l| !l.trim().is_empty())
                    .map(|l| l.trim().trim_start_matches('#').trim().to_owned());
                card.description = preview;
            }
            card.updated_at = now_epoch_ms();
        }
        self.library.bodies.insert(id.clone(), body.clone());
        if let Some(ref sink) = self.persistence {
            sink.update_item(&id, Some(title), body, note);
        }
        self.detail_dirty = false;
        self.toast = Some(ToastNotice {
            message: "Saved changes.".to_owned(),
            is_error: false,
        });
    }

    /// Toggles membership of `item_id` in regular `space_id`.
    pub fn toggle_item_space(&mut self, space_id: &str, item_id: &str) {
        let members = self
            .library
            .space_members
            .entry(space_id.to_owned())
            .or_default();
        let added = if members.remove(item_id) {
            false
        } else {
            members.insert(item_id.to_owned());
            true
        };
        if let Some(ref sink) = self.persistence {
            sink.set_space_membership(space_id, item_id, added);
        }
    }

    /// Advances or rewinds the Shuffle deck.
    pub fn step_shuffle(&mut self, delta: isize) {
        let count = self.library.active_count();
        if count == 0 {
            self.library.shuffle_index = 0;
            return;
        }
        let cur = self.library.shuffle_index.cast_signed();
        let next = (cur + delta)
            .rem_euclid(count.cast_signed())
            .cast_unsigned();
        self.library.shuffle_index = next;
    }

    /// Reconciles Blot mascot expression with current app state.
    pub fn sync_mascot_mood(&mut self) {
        if self.library.error_banner.is_some() {
            self.mascot.set_state(FigureStateId::Idle, self.clock_secs);
            self.mascot
                .set_expression(Some(FigureExpressionId::Triste), self.clock_secs);
        } else if self.library.active_jobs > 0 {
            self.mascot
                .set_state(FigureStateId::Notify, self.clock_secs);
            self.mascot
                .set_expression(Some(FigureExpressionId::Attentif), self.clock_secs);
        } else if self.search_focused || !self.search.text.is_empty() {
            self.mascot
                .set_state(FigureStateId::InklingDriftFaced, self.clock_secs);
            self.mascot
                .set_expression(Some(FigureExpressionId::Curieux), self.clock_secs);
        } else {
            self.mascot
                .set_state(FigureStateId::InklingDriftFaced, self.clock_secs);
            self.mascot
                .set_expression(Some(FigureExpressionId::Neutre), self.clock_secs);
        }
    }

    pub(super) fn load_detail_buffers(&mut self, id: &str) {
        let title = self
            .library
            .card_by_id(id)
            .and_then(|c| c.title.clone())
            .unwrap_or_default();
        let body = self.library.bodies.get(id).cloned().unwrap_or_default();
        self.detail_title = TextEdit::new(title);
        self.detail_body = TextEdit::new(body);
        self.detail_note = TextEdit::new("");
        self.detail_dirty = false;
        self.reader_mode = self
            .library
            .card_by_id(id)
            .is_some_and(|c| c.has_article_content || self.library.articles.contains_key(id));
    }
}
