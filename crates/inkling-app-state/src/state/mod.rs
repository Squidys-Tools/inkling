//! Root state machine for Inkling's native Anomaly Rune desktop client.
//!
//! All mutations are pure and deterministic; persistence is bridged asynchronously
//! through [`crate::backend::PersistenceSink`] so the frame loop never performs I/O.

pub mod capture;
mod capture_submit;
pub mod library;
mod mutations;
pub mod navigation;
pub mod settings;

use std::collections::HashSet;
use std::sync::Arc;

use inkling_mascot_wasm::figure::{FigureEngine, FigureExpressionId, FigureStateId};
use inkling_protocol::LibraryCard;
use inkling_rune_kit::InklingThemeMode;
use rune::TextEdit;
use rune_kit::shell::{PaneState, Reorder};

pub use capture::{CaptureForm, NewSpaceForm};
pub use library::{CardSize, KindFilter, LibraryStore};
pub use navigation::{CaptureTab, ModalKind, Route, SettingsTab};
pub use settings::{ReaderWidth, SettingsState, UpdateChannel, UpdateOffer};

use crate::backend::PersistenceSink;
use crate::platform::{PlatformKind, current_platform};

/// Lightweight transient notification banner shown at the bottom edge of the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastNotice {
    pub message: String,
    pub is_error: bool,
}

/// Live root state owned by Rune's `App<InklingApp>` and `Runtime<InklingApp>`.
pub struct InklingApp {
    pub platform: PlatformKind,
    pub route: Route,
    pub previous_route: Route,
    pub modal: Option<ModalKind>,
    pub sidebar: PaneState,
    pub inspector: PaneState,
    pub space_reorder: Reorder,
    pub search: TextEdit,
    pub search_focused: bool,
    pub detail_title: TextEdit,
    pub detail_body: TextEdit,
    pub detail_note: TextEdit,
    pub detail_dirty: bool,
    pub reader_mode: bool,
    pub bom_search: TextEdit,
    pub space_rename: TextEdit,
    pub capture: CaptureForm,
    pub new_space: NewSpaceForm,
    pub library: LibraryStore,
    pub settings: SettingsState,
    pub mascot: FigureEngine,
    pub clock_secs: f64,
    pub toast: Option<ToastNotice>,
    pub persistence: Option<Arc<dyn PersistenceSink>>,
}

impl std::fmt::Debug for InklingApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InklingApp")
            .field("platform", &self.platform)
            .field("route", &self.route)
            .field("modal", &self.modal)
            .field("theme", &self.settings.theme)
            .field("cards", &self.library.cards.len())
            .field("spaces", &self.library.spaces.len())
            .finish_non_exhaustive()
    }
}

impl Default for InklingApp {
    fn default() -> Self {
        Self::new_empty()
    }
}

impl InklingApp {
    /// Creates an empty desktop app state (zero cards, zero spaces).
    #[must_use]
    pub fn new_empty() -> Self {
        Self {
            platform: current_platform(),
            route: Route::Everything,
            previous_route: Route::Everything,
            modal: None,
            sidebar: PaneState::new(244.0).range(188.0, 340.0),
            inspector: PaneState::new(300.0).range(240.0, 420.0).collapsed(),
            space_reorder: Reorder::new().gap(2.0),
            search: TextEdit::new(""),
            search_focused: false,
            detail_title: TextEdit::new(""),
            detail_body: TextEdit::new(""),
            detail_note: TextEdit::new(""),
            detail_dirty: false,
            reader_mode: false,
            bom_search: TextEdit::new(""),
            space_rename: TextEdit::new(""),
            capture: CaptureForm::default(),
            new_space: NewSpaceForm::default(),
            library: LibraryStore::default(),
            settings: SettingsState::default(),
            mascot: FigureEngine::new(
                FigureStateId::InklingDriftFaced,
                Some(FigureExpressionId::Neutre),
            ),
            clock_secs: 0.4,
            toast: None,
            persistence: None,
        }
    }

    /// Attaches an optional background persistence sink (`inkling-db` bridge).
    pub fn set_persistence(&mut self, sink: Arc<dyn PersistenceSink>) {
        self.persistence = Some(sink);
    }

    /// Navigates to `route` and closes any open modal overlay.
    pub fn navigate(&mut self, route: Route) {
        if !matches!(self.route, Route::Item(_)) {
            self.previous_route = self.route.clone();
        }
        self.modal = None;
        self.library.selected_ids.clear();
        self.library.focused_card_index = None;
        match &route {
            Route::Item(id) => self.load_detail_buffers(id),
            Route::Space(id) => {
                let name = self
                    .library
                    .space_by_id(id)
                    .map_or_default(|sp| sp.name.clone());
                self.space_rename = TextEdit::new(name);
            }
            _ => {}
        }
        self.route = route;
        self.sync_mascot_mood();
    }

    /// Opens an item detail view and loads its title/body/note into editor buffers.
    pub fn open_item(&mut self, id: impl Into<String>) {
        let item_id = id.into();
        if self.library.card_by_id(&item_id).is_none() {
            return;
        }
        self.navigate(Route::Item(item_id));
    }

    /// Returns from item detail view to the previous library/space/trash route.
    pub fn close_item(&mut self) {
        let back = self.previous_route.clone();
        self.route = back;
        self.reader_mode = false;
        self.sync_mascot_mood();
    }

    /// Opens any modal overlay.
    pub fn open_modal(&mut self, modal: ModalKind) {
        self.modal = Some(modal);
    }

    /// Opens the Settings sheet on `tab`.
    pub fn open_settings(&mut self, tab: SettingsTab) {
        self.modal = Some(ModalKind::Settings(tab));
    }

    /// Opens the Quick Capture modal on `tab`.
    pub fn open_capture(&mut self, tab: CaptureTab) {
        self.capture.validation_error = None;
        self.modal = Some(ModalKind::Capture(tab));
    }

    /// Opens the New Space creation dialog.
    pub fn open_new_space(&mut self) {
        self.new_space.reset();
        self.modal = Some(ModalKind::NewSpace);
    }

    /// Closes the active modal overlay if any.
    pub fn close_modal(&mut self) {
        self.modal = None;
    }

    /// Switches the active theme mode and persists the preference if connected.
    pub fn set_theme(&mut self, mode: InklingThemeMode) {
        self.settings.theme = mode;
        if let Some(ref sink) = self.persistence {
            sink.save_setting("appearance.theme", mode.label());
        }
    }

    /// Triggers a portable library backup export through the active persistence sink.
    pub fn export_library_backup(&mut self) {
        let Some(ref sink) = self.persistence else {
            self.toast = Some(ToastNotice {
                message: "No local library database attached.".to_owned(),
                is_error: true,
            });
            return;
        };
        match sink.export_backup() {
            Ok(summary) => {
                self.toast = Some(ToastNotice {
                    message: summary,
                    is_error: false,
                });
            }
            Err(err) => {
                self.toast = Some(ToastNotice {
                    message: err,
                    is_error: true,
                });
            }
        }
    }

    /// Runs a live software update check if wired to a host updater, otherwise reports local status.
    pub fn check_for_updates(&mut self) {
        let channel = self.settings.update_channel;
        if let Some(ref sink) = self.persistence
            && let Some(status) = sink.check_updates(channel)
        {
            self.settings.update_status = status;
            return;
        }
        self.settings.update_status =
            format!("Checked — v{} is current.", env!("CARGO_PKG_VERSION"));
    }

    pub fn set_update_channel(&mut self, channel: UpdateChannel) {
        self.settings.update_channel = channel;
        self.settings.update_offer = None;
        if let Some(ref sink) = self.persistence {
            sink.set_update_channel(channel);
        }
    }

    pub fn toggle_automatic_updates(&mut self) {
        self.settings.automatic_updates = !self.settings.automatic_updates;
        if let Some(ref sink) = self.persistence {
            sink.set_automatic_updates(self.settings.automatic_updates);
        }
    }

    /// Downloads or installs, whichever the Updates tab is offering.
    pub fn take_update_offer(&mut self) {
        if let (Some(sink), Some(offer)) = (&self.persistence, &self.settings.update_offer) {
            sink.start_update(offer);
        }
    }

    /// Steps card size density up (`+1`) or down (`-1`).
    pub fn step_card_size(&mut self, delta: i8) {
        self.library.card_size = self.library.card_size.step(delta);
    }

    /// Resets card size density to Balanced (`Medium`).
    pub fn reset_card_size(&mut self) {
        self.library.card_size = CardSize::Medium;
    }

    /// Marks the search bar as focused (and updates Blot's curious gaze).
    pub fn focus_search(&mut self) {
        self.modal = None;
        if matches!(self.route, Route::Item(_) | Route::Onboarding) {
            self.route = Route::Everything;
        }
        self.search_focused = true;
        self.sync_mascot_mood();
    }

    /// Clears search query text and kind filter.
    pub fn clear_search(&mut self) {
        self.search = TextEdit::new("");
        self.library.kind_filter = KindFilter::All;
        self.sync_mascot_mood();
    }

    /// Returns the cards visible in the current scope (`Everything`, `Space`, or `Trash`).
    #[must_use]
    pub fn current_visible_cards(&self) -> Vec<&LibraryCard> {
        let query = self.search.text.as_str();
        match &self.route {
            Route::Everything => self.library.visible_cards(false, None, query),
            Route::Space(id) => self.library.visible_cards(false, Some(id.as_str()), query),
            Route::Trash => self.library.visible_cards(true, None, query),
            Route::Shuffle => self.library.visible_cards(false, None, ""),
            Route::Item(_) | Route::Onboarding => Vec::new(),
        }
    }

    /// Selects every card currently visible in the grid.
    pub fn select_all_visible(&mut self) {
        let ids: HashSet<String> = self
            .current_visible_cards()
            .into_iter()
            .map(|c| c.id.clone())
            .collect();
        self.library.selected_ids = ids;
    }

    /// Clears all selected cards.
    pub fn clear_selection(&mut self) {
        self.library.selected_ids.clear();
    }

    /// Toggles selection of a single card id.
    pub fn toggle_select(&mut self, id: &str) {
        if !self.library.selected_ids.remove(id) {
            self.library.selected_ids.insert(id.to_owned());
        }
    }

    /// Moves keyboard card focus by `delta` within the current visible grid.
    pub fn move_card_focus(&mut self, delta: isize) {
        let len = self.current_visible_cards().len();
        if len == 0 {
            self.library.focused_card_index = None;
            return;
        }
        let next = match self.library.focused_card_index {
            None => 0,
            Some(cur) => {
                let signed = cur.cast_signed() + delta;
                signed.rem_euclid(len.cast_signed()).cast_unsigned()
            }
        };
        self.library.focused_card_index = Some(next);
    }

    /// Opens the currently keyboard-focused card in Item Detail.
    pub fn open_focused_card(&mut self) -> bool {
        let Some(idx) = self.library.focused_card_index else {
            return false;
        };
        let Some(id) = self.current_visible_cards().get(idx).map(|c| c.id.clone()) else {
            return false;
        };
        self.open_item(id);
        true
    }

    /// Toggles the Quick Preview modal for the currently keyboard-focused card.
    pub fn toggle_quick_preview_focused(&mut self) -> bool {
        if matches!(self.modal, Some(ModalKind::QuickPreview(_))) {
            self.modal = None;
            return true;
        }
        let Some(idx) = self.library.focused_card_index else {
            return false;
        };
        let Some(id) = self.current_visible_cards().get(idx).map(|c| c.id.clone()) else {
            return false;
        };
        self.load_detail_buffers(&id);
        self.modal = Some(ModalKind::QuickPreview(id));
        true
    }
}

#[allow(clippy::cast_possible_truncation)]
pub(super) fn now_epoch_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}
