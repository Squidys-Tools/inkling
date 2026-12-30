//! Library mutations: archiving, trash emptying, detail saving and Space membership.

use crate::rich_note::RichNote;
use std::time::{Duration, Instant};

use inkling_protocol::{CardMetadata, ItemKind, LibraryCard, SpaceColor, SpaceKind};
use rune::TextEdit;
use uuid::Uuid;

use super::{
    DeleteTarget, DeletedSpace, InklingApp, ModalKind, Route, ToastNotice, kind_name, now_epoch_ms,
};

fn is_sample_card(card: &LibraryCard) -> bool {
    card.metadata.sample == Some(true) || card.id.starts_with("sample-")
}

/// How long the person stops typing before their note is written.
const NOTE_PAUSE: Duration = Duration::from_millis(800);

/// The words the item editor held when it was opened or last saved.
#[derive(Debug, Clone, Default)]
pub(super) struct DetailText {
    title: String,
    body: String,
    note: String,
}

impl InklingApp {
    /// Moves all selected cards to Trash (or restores them when in Trash).
    pub fn archive_or_restore_selected(&mut self, archived: bool) {
        let ids: Vec<String> = self.library.selected_ids.iter().cloned().collect();
        if ids.is_empty() {
            return;
        }
        self.set_items_archived(&ids, archived);
    }

    /// Archives or restores a single item by id.
    pub fn set_item_archived(&mut self, id: &str, archived: bool) {
        if let Some(card) = self.library.cards.iter_mut().find(|c| c.id == id) {
            card.archived = archived;
        }
        if let Some(ref sink) = self.persistence {
            sink.set_archived(id, archived);
        }
        self.toast = Some(if archived {
            ToastNotice::with_undo_trash("Moved item to Trash.", vec![id.to_owned()])
        } else {
            ToastNotice::info("Restored item to library.")
        });
        if archived && self.route == Route::Item(id.to_owned()) {
            self.close_item();
        }
    }

    /// Restores every item currently in Trash back to the active library.
    pub fn restore_all_trash(&mut self) {
        let restored_ids: Vec<String> = self
            .library
            .cards
            .iter()
            .filter(|c| c.archived)
            .map(|c| c.id.clone())
            .collect();
        if restored_ids.is_empty() {
            return;
        }
        for id in &restored_ids {
            if let Some(card) = self.library.cards.iter_mut().find(|c| &c.id == id) {
                card.archived = false;
            }
            if let Some(ref sink) = self.persistence {
                sink.set_archived(id, false);
            }
        }
        self.library.selected_ids.clear();
        self.toast = Some(ToastNotice::info(format!(
            "Restored {} item(s) from Trash.",
            restored_ids.len()
        )));
    }

    /// Opens the question that comes before a permanent delete, which cannot be undone.
    pub fn ask_to_delete(&mut self, target: DeleteTarget) {
        if target == DeleteTarget::Trash && !self.library.cards.iter().any(|c| c.archived) {
            return;
        }
        self.open_modal(ModalKind::ConfirmDelete(target));
    }

    /// Deletes what the open question names.
    pub fn confirm_delete(&mut self) {
        let Some(ModalKind::ConfirmDelete(target)) = self.modal.clone() else {
            return;
        };
        self.close_modal();
        match target {
            DeleteTarget::Item(id) => self.delete_item_permanently(&id),
            DeleteTarget::Trash => self.empty_trash(),
        }
    }

    /// Permanently deletes a single item from the library and SQLite.
    pub fn delete_item_permanently(&mut self, id: &str) {
        let before = self.library.cards.len();
        self.library.cards.retain(|c| c.id != id);
        if self.library.cards.len() == before {
            return;
        }
        self.library.bodies.remove(id);
        self.library.articles.remove(id);
        self.library.notes.remove(id);
        self.library.selected_ids.remove(id);
        for members in self.library.space_members.values_mut() {
            members.remove(id);
        }
        if let Some(ref sink) = self.persistence {
            sink.delete_item(id);
        }
        if self.route == Route::Item(id.to_owned()) {
            self.close_item();
        }
        self.toast = Some(ToastNotice::info("Permanently deleted item."));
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
            self.library.notes.remove(id);
            for members in self.library.space_members.values_mut() {
                members.remove(id);
            }
        }
        if let Some(ref sink) = self.persistence {
            sink.empty_trash();
        }
        self.toast = Some(ToastNotice::info(format!(
            "Permanently deleted {} item(s).",
            removed_ids.len()
        )));
    }

    /// Returns the number of built-in starter sample items currently in the library.
    #[must_use]
    pub fn sample_item_count(&self) -> usize {
        self.library
            .cards
            .iter()
            .filter(|c| !c.archived && is_sample_card(c))
            .count()
    }

    /// Removes all starter sample items from the library and persists the removal.
    pub fn remove_sample_items(&mut self) {
        let removed_ids: Vec<String> = self
            .library
            .cards
            .iter()
            .filter(|c| is_sample_card(c))
            .map(|c| c.id.clone())
            .collect();
        if removed_ids.is_empty() {
            self.samples_banner_dismissed = true;
            return;
        }
        self.library.cards.retain(|c| !is_sample_card(c));
        for id in &removed_ids {
            self.library.bodies.remove(id);
            self.library.articles.remove(id);
            self.library.notes.remove(id);
            self.library.selected_ids.remove(id);
            for members in self.library.space_members.values_mut() {
                members.remove(id);
            }
            if self.route == Route::Item(id.clone()) {
                self.detail_dirty = false;
                self.route = Route::Everything;
            }
        }
        if let Some(ref sink) = self.persistence {
            sink.remove_samples();
        }
        self.samples_banner_dismissed = true;
        self.toast = Some(ToastNotice::info(format!(
            "Removed {} sample item(s).",
            removed_ids.len()
        )));
    }

    /// Writes what has been typed in the open item and not saved, as the window closes.
    pub fn save_unsaved_edits(&mut self) {
        if self.detail_dirty && matches!(self.route, Route::Item(_)) {
            self.save_active_detail();
        }
    }

    /// Writes the person's note once they stop typing. Returns how much longer to wait, if
    /// they have not.
    pub fn save_note_if_settled(&mut self, now: Instant) -> Option<Duration> {
        let Route::Item(ref id) = self.route else {
            self.note_typed = None;
            return None;
        };
        if self.detail_note.text == self.detail_loaded.note {
            self.note_typed = None;
            return None;
        }
        match &self.note_typed {
            Some((typed, since)) if *typed == self.detail_note.text => {
                let wait = NOTE_PAUSE.saturating_sub(now.saturating_duration_since(*since));
                if !wait.is_zero() {
                    return Some(wait);
                }
            }
            _ => {
                self.note_typed = Some((self.detail_note.text.clone(), now));
                return Some(NOTE_PAUSE);
            }
        }
        let id = id.clone();
        let note = self.detail_note.text.clone();
        self.note_typed = None;
        self.detail_loaded.note.clone_from(&note);
        self.hold_note(&id, &note);
        if let Some(card) = self.library.cards.iter_mut().find(|c| c.id == id) {
            card.updated_at = now_epoch_ms();
            card.metadata.sample = None;
        }
        if let Some(ref sink) = self.persistence {
            sink.update_item(&id, None, None, Some(note));
        }
        self.detail_dirty = self.detail_title.text.trim() != self.detail_loaded.title.trim()
            || self.detail_body.text != self.detail_loaded.body;
        None
    }

    fn hold_note(&mut self, id: &str, note: &str) {
        if note.trim().is_empty() {
            self.library.notes.remove(id);
        } else {
            self.library.notes.insert(id.to_owned(), note.to_owned());
        }
    }

    /// Saves edits from the active item detail buffers back into the library and persistence sink.
    pub fn save_active_detail(&mut self) {
        let Route::Item(ref id) = self.route else {
            return;
        };
        let id = id.clone();
        let draft = DetailText {
            title: self.detail_title.text.trim().to_owned(),
            body: self.detail_body.text.clone(),
            note: self.detail_note.text.clone(),
        };
        // Only what was changed here is written. Background reading can fill an item's
        // title and text after it was loaded, and an untouched field must not undo that.
        let loaded = std::mem::replace(&mut self.detail_loaded, draft.clone());
        let title = (draft.title != loaded.title.trim()).then_some(draft.title);
        let body = (draft.body != loaded.body).then_some(draft.body);
        let note = (draft.note != loaded.note).then_some(draft.note);
        self.detail_dirty = false;
        self.toast = Some(ToastNotice::info("Saved changes."));
        if title.is_none() && body.is_none() && note.is_none() {
            return;
        }

        if let Some(card) = self.library.cards.iter_mut().find(|c| c.id == id) {
            if let Some(ref title) = title {
                card.title = (!title.is_empty()).then(|| title.clone());
            }
            // Keep the card saying what it will say on the next launch.
            if let Some(ref body) = body {
                match ItemKind::parse_or_default(&card.kind) {
                    ItemKind::Note => {
                        card.description = Some(body.trim().chars().take(200).collect());
                    }
                    ItemKind::Quote if card.title.as_deref() == Some(loaded.body.trim()) => {
                        card.title = Some(body.trim().to_owned());
                    }
                    _ => {}
                }
            }
            card.updated_at = now_epoch_ms();
            // A sample the person has written in is theirs, and Remove samples keeps it.
            card.metadata.sample = None;
        }
        if let Some(ref body) = body {
            self.library.bodies.insert(id.clone(), body.clone());
            if self.library.articles.contains_key(&id) {
                self.library.articles.insert(id.clone(), body.clone());
            }
            // The words were rewritten, so the shape they were saved with no longer fits.
            self.library.formatted.take_if(|(held, _)| *held == id);
        }
        if let Some(ref note) = note {
            self.hold_note(&id, note);
        }
        if let Some(ref sink) = self.persistence {
            sink.update_item(&id, title, body, note);
        }
    }

    /// Returns the active regular Space ID when currently browsing a manual Space.
    pub(super) fn active_regular_space_id(&self) -> Option<String> {
        let Route::Space(ref sid) = self.route else {
            return None;
        };
        self.library
            .space_by_id(sid)
            .filter(|sp| sp.kind == SpaceKind::Regular)
            .map(|sp| sp.id.clone())
    }

    /// Assigns `item_id` to `space_id` in both in-memory state and SQLite persistence.
    pub(super) fn assign_item_to_space(&mut self, space_id: &str, item_id: &str) {
        self.library
            .space_members
            .entry(space_id.to_owned())
            .or_default()
            .insert(item_id.to_owned());
        if let Some(ref sink) = self.persistence {
            sink.set_space_membership(space_id, item_id, true);
        }
    }

    /// Creates a brand-new untitled note immediately and opens it in the Focus Note Editor.
    pub fn create_untitled_note_and_open(&mut self) {
        let active_space = self.active_regular_space_id();
        let now = now_epoch_ms();
        let id = Uuid::now_v7().to_string();
        let card = LibraryCard {
            id: id.clone(),
            kind: ItemKind::Note.as_str().to_owned(),
            title: None,
            description: None,
            source_url: None,
            source_label: Some("Quick note".to_owned()),
            local_asset_path: None,
            thumbnail_path: None,
            palette: None,
            ocr_text: String::new(),
            created_at: now,
            updated_at: now,
            archived: false,
            has_article_content: false,
            metadata: CardMetadata::default(),
        };
        if let Some(ref sink) = self.persistence {
            sink.create_note(&card, "");
        }
        self.library.bodies.insert(id.clone(), String::new());
        self.library.cards.insert(0, card);
        if let Some(sid) = active_space {
            self.assign_item_to_space(&sid, &id);
        }
        self.open_item(id);
    }

    /// Renames the currently active Space from `self.space_rename` and persists to SQLite.
    pub fn rename_active_space(&mut self) {
        let Route::Space(ref id) = self.route else {
            return;
        };
        let id = id.clone();
        let kind = self
            .library
            .space_by_id(&id)
            .map_or("Pile", |space| kind_name(space.kind));
        let trimmed = self.space_rename.text.trim().to_owned();
        if trimmed.is_empty() {
            self.toast = Some(ToastNotice::error(format!("{kind} name cannot be empty.")));
            return;
        }
        let duplicate = self
            .library
            .spaces
            .iter()
            .any(|sp| sp.id != id && sp.name.eq_ignore_ascii_case(&trimmed));
        if duplicate {
            self.toast = Some(ToastNotice::error(format!(
                "A {kind} named “{trimmed}” already exists."
            )));
            return;
        }
        if let Some(space) = self.library.spaces.iter_mut().find(|sp| sp.id == id) {
            space.name.clone_from(&trimmed);
            space.updated_at = now_epoch_ms();
        }
        if let Some(ref sink) = self.persistence {
            sink.update_space(&id, Some(trimmed.clone()), None);
        }
        self.toast = Some(ToastNotice::info(format!("Renamed {kind} to “{trimmed}”.")));
    }

    /// Saves the search typed into the open Trail's search line. An empty line keeps the
    /// saved search, since an empty Trail would only repeat Everything.
    pub fn update_active_smart_space_query(&mut self) {
        let Route::Space(ref id) = self.route else {
            return;
        };
        let id = id.clone();
        let typed = self.space_smart_query.text.trim().to_owned();
        let Some(space) = self.library.spaces.iter_mut().find(|sp| sp.id == id) else {
            return;
        };
        if typed.is_empty() {
            self.reset_trail_search();
            return;
        }
        if space.query.text.as_deref() == Some(typed.as_str()) {
            return;
        }
        space.query.text = Some(typed);
        space.updated_at = now_epoch_ms();
        let query = space.query.clone();
        // What the old search found no longer says what the Trail holds.
        self.library.trails.remove(&id);
        if let Some(sink) = &self.persistence {
            sink.update_space_query(&id, &query);
        }
        self.toast = Some(ToastNotice::info("Updated Trail search."));
    }

    /// Puts the saved search back in the open Trail's search line.
    pub fn reset_trail_search(&mut self) {
        let Route::Space(ref id) = self.route else {
            return;
        };
        let saved = self
            .library
            .space_by_id(id)
            .and_then(|space| space.query.text.clone())
            .unwrap_or_default();
        self.space_smart_query = TextEdit::new(saved);
    }

    /// Opens the new Trail form on the search in the search field.
    pub fn save_search_as_trail(&mut self) {
        let query = self.search.text.trim().to_owned();
        self.open_new_space();
        self.new_space.kind = SpaceKind::Smart;
        self.new_space.smart_text = TextEdit::new(query);
    }

    /// Updates a Space's color and persists to SQLite.
    pub fn recolor_space(&mut self, space_id: &str, color: SpaceColor) {
        if let Some(space) = self.library.spaces.iter_mut().find(|sp| sp.id == space_id) {
            space.color = color;
            space.updated_at = now_epoch_ms();
        }
        if let Some(ref sink) = self.persistence {
            sink.update_space(space_id, None, Some(color));
        }
    }

    /// Deletes a Space (preserving all library items), stashing it for Undo, and navigates back to `Everything`.
    pub fn delete_space(&mut self, space_id: &str) {
        let Some(pos) = self.library.spaces.iter().position(|sp| sp.id == space_id) else {
            return;
        };
        let removed = self.library.spaces.remove(pos);
        let members = self
            .library
            .space_members
            .remove(space_id)
            .unwrap_or_default();
        let removed_name = removed.name.clone();
        let kind = kind_name(removed.kind);
        let excluded = self
            .library
            .trail_exclusions
            .remove(space_id)
            .unwrap_or_default();
        self.last_deleted_space = Some(DeletedSpace {
            space: removed,
            members,
            excluded,
        });
        if let Some(ref sink) = self.persistence {
            sink.delete_space(space_id);
        }
        if matches!(&self.route, Route::Space(id) if id == space_id) {
            self.navigate(Route::Everything);
        }
        self.toast = Some(ToastNotice::with_undo_space(format!(
            "Deleted {kind} “{removed_name}”."
        )));
    }

    /// Restores the most recently deleted Space and its item memberships (both UI and SQLite).
    pub fn undo_delete_space(&mut self) {
        let Some(DeletedSpace {
            space,
            members,
            excluded,
        }) = self.last_deleted_space.take()
        else {
            return;
        };
        let space_id = space.id.clone();
        let space_name = space.name.clone();
        let kind = kind_name(space.kind);
        if let Some(ref sink) = self.persistence {
            sink.create_space(&space);
            for item_id in &members {
                sink.set_space_membership(&space_id, item_id, true);
            }
            for item_id in &excluded {
                sink.set_space_membership(&space_id, item_id, false);
            }
        }
        if !excluded.is_empty() {
            self.library
                .trail_exclusions
                .insert(space_id.clone(), excluded);
        }
        self.library.spaces.push(space);
        self.library.spaces.sort_by_key(|sp| sp.position);
        if !members.is_empty() {
            self.library.space_members.insert(space_id.clone(), members);
        }
        self.navigate(Route::Space(space_id));
        self.toast = Some(ToastNotice::info(format!(
            "Restored {kind} “{space_name}”."
        )));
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

    /// Shows in the open editor what arrived from elsewhere. It counts as loaded, so saving
    /// does not write it back.
    pub(super) fn refresh_detail_buffers(&mut self, id: &str) {
        let title = self
            .library
            .card_by_id(id)
            .and_then(|c| c.title.clone())
            .unwrap_or_default();
        let body = self.library.bodies.get(id).cloned().unwrap_or_default();
        let note = self.library.notes.get(id).cloned().unwrap_or_default();
        // A field that did not change keeps its cursor.
        if self.detail_title.text != title {
            self.detail_title = TextEdit::new(title.clone());
        }
        if self.detail_body.text != body {
            self.detail_body = TextEdit::new(body.clone());
            self.open_rich_note(id);
        }
        if self.detail_note.text != note {
            self.detail_note = TextEdit::new(note.clone());
        }
        self.detail_loaded = DetailText { title, body, note };
    }

    /// Ticks or unticks the `nth` to-do in the open note's text, and keeps it.
    pub fn set_note_task(&mut self, nth: usize, checked: bool) {
        let mut body = self.detail_body.text.clone();
        let Some(at) = task_markers(&body).nth(nth) else {
            return;
        };
        body.replace_range(at + 1..at + 2, if checked { "x" } else { " " });
        self.detail_body = TextEdit::new(body);
        if let Route::Item(id) = self.route.clone() {
            self.open_rich_note(&id);
        }
        self.save_active_detail();
        self.toast = None;
    }

    /// The open note as formatted text, while it still stands for the note's words.
    #[must_use]
    pub fn rich_note(&self) -> Option<&RichNote> {
        self.detail_rich
            .as_ref()
            .filter(|note| note.markdown() == self.detail_body.text)
    }

    /// The text the note's editor types into.
    pub fn note_field(&mut self) -> &mut TextEdit {
        match &mut self.detail_rich {
            Some(note) if note.markdown() == self.detail_body.text => &mut note.edit,
            _ => {
                self.detail_dirty = true;
                &mut self.detail_body
            }
        }
    }

    /// Keeps the note's words in step with what was typed into the formatted text.
    pub fn rich_note_changed(&mut self, typed: bool) {
        let Some(note) = &mut self.detail_rich else {
            return;
        };
        if note.markdown() != self.detail_body.text {
            return;
        }
        let markdown = note.changed(typed);
        if markdown != self.detail_body.text {
            self.detail_body = TextEdit::new(markdown);
            self.detail_dirty = true;
        }
    }

    fn open_rich_note(&mut self, id: &str) {
        let note = self
            .library
            .card_by_id(id)
            .is_some_and(|card| ItemKind::parse_or_default(&card.kind) == ItemKind::Note);
        self.detail_rich = note
            .then(|| RichNote::new(&self.detail_body.text))
            .flatten();
    }

    pub(super) fn load_detail_buffers(&mut self, id: &str) {
        let title = self
            .library
            .card_by_id(id)
            .and_then(|c| c.title.clone())
            .unwrap_or_default();
        let body = self.library.bodies.get(id).cloned().unwrap_or_default();
        let note = self.library.notes.get(id).cloned().unwrap_or_default();
        self.detail_loaded = DetailText {
            title: title.clone(),
            body: body.clone(),
            note: note.clone(),
        };
        self.detail_title = TextEdit::new(title);
        self.detail_body = TextEdit::new(body);
        self.detail_note = TextEdit::new(note);
        self.detail_dirty = false;
        self.open_rich_note(id);
        if let Some(article) = self.library.articles.get(id) {
            let embedded = super::pictures::embedded_markdown_images(article);
            if !embedded.is_empty() {
                self.pictures.hold(&embedded);
            }
        }
        // An item opens on what was saved. Only an empty note opens ready to be written.
        self.reader_mode = self.library.card_by_id(id).is_some_and(|c| {
            c.has_article_content
                || self.library.articles.contains_key(id)
                || match ItemKind::parse_or_default(&c.kind) {
                    ItemKind::Note => !self.detail_body.text.trim().is_empty(),
                    ItemKind::Image | ItemKind::Quote => false,
                    _ => true,
                }
        });
    }
}

/// Where each to-do marker (`[ ]`, `[x]` or `[~]`) starts in Markdown.
pub fn task_markers(markdown: &str) -> impl Iterator<Item = usize> + '_ {
    markdown.match_indices('[').map(|(at, _)| at).filter(|&at| {
        matches!(
            markdown.get(at..at + 3),
            Some("[ ]" | "[x]" | "[X]" | "[~]")
        )
    })
}
