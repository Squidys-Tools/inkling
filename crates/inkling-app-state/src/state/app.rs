//! Root [`InklingApp`] state structure, navigation, search, focus, and host action dispatch.

use std::collections::HashSet;
use std::sync::Arc;

use inkling_mascot_wasm::figure::{FigureEngine, FigureExpressionId, FigureStateId};
use inkling_rune_kit::BlotLive;

use super::blot::BlotMotion;
use inkling_protocol::{ItemKind, LibraryCard, Space, SpaceKind};
use inkling_rune_kit::InklingThemeMode;
use rune::TextEdit;
use rune_kit::StageZoom;
use rune_kit::shell::{PaneState, Reorder};

use super::capture::{CaptureForm, NewSpaceForm};
use super::card_menu::{CardMenu, SpaceMenu};
use super::library::{CardSize, KindFilter, LibraryAnswer, LibraryStore};
use super::link_import::ImportPlan;
use super::live::BackendFeed;
use super::mutations::DetailText;
use super::navigation::{CaptureTab, ModalKind, Route, SettingsTab};
use super::pdf::PdfReader;
use super::pictures::Pictures;
use super::settings::{ReaderWidth, SettingsState, UpdateChannel, UpdateNotice};
use super::video::VideoStage;
use crate::backend::PersistenceSink;
use crate::platform::{PlatformKind, current_platform};

/// Lightweight transient notification banner shown at the bottom edge of the workspace.
/// Said when something saved again opens what the library already had.
pub(super) const ALREADY_SAVED: &str = "Already in your library.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastNotice {
    pub message: String,
    pub is_error: bool,
    pub action_label: Option<String>,
    pub undo_space_delete: bool,
    pub undo_import: bool,
    /// Items just moved to the Trash, for Undo to bring back.
    pub restorable: Vec<String>,
    /// Filing just done, for Undo to reverse.
    pub refile: Option<Refile>,
}

/// A Pile or Trail just deleted, kept for Undo.
#[derive(Debug, Clone)]
pub struct DeletedSpace {
    pub space: Space,
    pub members: HashSet<String>,
    pub excluded: HashSet<String>,
}

/// Items just put in a Pile, or just taken out of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refile {
    pub pile: String,
    /// Only the items the change touched.
    pub ids: Vec<String>,
    pub added: bool,
}

impl ToastNotice {
    /// Creates a toast offering to take back the import just made.
    #[must_use]
    pub fn with_undo_import(message: impl Into<String>) -> Self {
        Self {
            action_label: Some("Undo".to_owned()),
            undo_import: true,
            ..Self::info(message)
        }
    }

    /// Creates a toast offering to bring back what was just moved to the Trash.
    #[must_use]
    pub fn with_undo_trash(message: impl Into<String>, ids: Vec<String>) -> Self {
        Self {
            action_label: Some("Undo".to_owned()),
            restorable: ids,
            ..Self::info(message)
        }
    }

    /// Creates a toast offering to reverse some filing.
    #[must_use]
    pub fn with_undo_filing(message: impl Into<String>, refile: Refile) -> Self {
        Self {
            action_label: Some("Undo".to_owned()),
            refile: Some(refile),
            ..Self::info(message)
        }
    }

    /// Creates an informational toast with no action button.
    #[must_use]
    pub fn info(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            is_error: false,
            action_label: None,
            undo_space_delete: false,
            undo_import: false,
            restorable: Vec::new(),
            refile: None,
        }
    }

    /// Creates an error toast with no action button.
    #[must_use]
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            is_error: true,
            action_label: None,
            undo_space_delete: false,
            undo_import: false,
            restorable: Vec::new(),
            refile: None,
        }
    }

    /// Creates a toast offering an inline Undo action to restore the last deleted Space.
    #[must_use]
    pub fn with_undo_space(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            is_error: false,
            action_label: Some("Undo".to_owned()),
            undo_space_delete: true,
            undo_import: false,
            restorable: Vec::new(),
            refile: None,
        }
    }
}

/// Live root state owned by Rune's `App<InklingApp>` and `Runtime<InklingApp>`.
#[allow(clippy::struct_excessive_bools)]
pub struct InklingApp {
    pub platform: PlatformKind,
    pub route: Route,
    pub previous_route: Route,
    /// Items opened before the open one, the last one last, for going back to.
    pub viewed_back: Vec<String>,
    /// Items gone back from, for going forward to again.
    pub viewed_ahead: Vec<String>,
    /// The card last picked or dropped by hand, where a Shift-click picks from.
    pub pick_anchor: Option<String>,
    /// Whether the picked cards' list of Piles is open.
    pub pile_picker_open: bool,
    pub modal: Option<ModalKind>,
    /// A chosen file's links, waiting for the person to agree to import them.
    pub pending_import: Option<ImportPlan>,
    pub sidebar: PaneState,
    pub inspector: PaneState,
    pub space_reorder: Reorder,
    pub search: TextEdit,
    pub search_focused: bool,
    /// The search text the library was last asked about.
    pub asked_query: String,
    pub detail_title: TextEdit,
    pub detail_body: TextEdit,
    /// The open note as formatted text, when editing it so would not rewrite it.
    pub detail_rich: Option<crate::rich_note::RichNote>,
    pub detail_note: TextEdit,
    pub detail_dirty: bool,
    pub(super) detail_loaded: DetailText,
    /// The note as last typed and not yet written, and when it was typed.
    pub(super) note_typed: Option<(String, std::time::Instant)>,
    pub reader_mode: bool,
    pub bom_search: TextEdit,
    pub space_rename: TextEdit,
    pub space_smart_query: TextEdit,
    /// Words in the grid's add tile, kept until they are saved.
    pub add_tile: TextEdit,
    /// Wheel and pinch movement not yet worth a card size step.
    pinched: f32,
    pub last_deleted_space: Option<DeletedSpace>,
    pub samples_banner_dismissed: bool,
    pub capture: CaptureForm,
    pub new_space: NewSpaceForm,
    pub library: LibraryStore,
    pub settings: SettingsState,
    pub mascot: FigureEngine,
    pub clock_secs: f64,
    pub blot: BlotLive,
    pub(super) blot_motion: BlotMotion,
    pub toast: Option<ToastNotice>,
    pub persistence: Option<Arc<dyn PersistenceSink>>,
    pub pictures: Pictures,
    /// Where the grid last put each card it shows, for the arrow keys.
    pub grid_places: std::cell::RefCell<Vec<super::CardPlace>>,
    /// How far the open picture is zoomed in.
    pub zoom: StageZoom,
    pub pdf: PdfReader,
    pub video: VideoStage,
    /// Changes made while the window is open; absent in the demo.
    pub feed: Option<BackendFeed>,
    /// A browser waiting to be allowed to save to this library.
    pub pairing_request: Option<String>,
    /// What the backend was last told about screenshot auto-import.
    pub screenshot_import: Option<bool>,
    pub card_menu: Option<CardMenu>,
    pub space_menu: Option<SpaceMenu>,
    pub shuffle: super::ShuffleRun,
    /// The sidebar row a drag is over.
    pub drop_row: Option<String>,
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
            viewed_back: Vec::new(),
            viewed_ahead: Vec::new(),
            pick_anchor: None,
            pile_picker_open: false,
            modal: None,
            pending_import: None,
            sidebar: PaneState::new(244.0).range(188.0, 340.0),
            inspector: PaneState::new(300.0).range(240.0, 420.0).collapsed(),
            space_reorder: Reorder::new().gap(2.0),
            search: TextEdit::new(""),
            search_focused: false,
            asked_query: String::new(),
            detail_title: TextEdit::new(""),
            detail_body: TextEdit::new(""),
            detail_rich: None,
            detail_note: TextEdit::new(""),
            detail_dirty: false,
            detail_loaded: DetailText::default(),
            note_typed: None,
            reader_mode: false,
            bom_search: TextEdit::new(""),
            space_rename: TextEdit::new(""),
            space_smart_query: TextEdit::new(""),
            add_tile: TextEdit::new(""),
            pinched: 0.0,
            last_deleted_space: None,
            samples_banner_dismissed: false,
            capture: CaptureForm::default(),
            new_space: NewSpaceForm::default(),
            library: LibraryStore::default(),
            settings: SettingsState::default(),
            mascot: FigureEngine::new(
                FigureStateId::InklingDriftFaced,
                Some(FigureExpressionId::Neutre),
            ),
            clock_secs: 0.4,
            blot: BlotLive::default(),
            blot_motion: BlotMotion::default(),
            toast: None,
            persistence: None,
            pictures: Pictures::default(),
            grid_places: std::cell::RefCell::default(),
            zoom: StageZoom::new(),
            pdf: PdfReader::default(),
            video: VideoStage::default(),
            feed: None,
            pairing_request: None,
            screenshot_import: None,
            card_menu: None,
            space_menu: None,
            shuffle: super::ShuffleRun::default(),
            drop_row: None,
        }
    }

    /// Attaches an optional background persistence sink (`inkling-db` bridge).
    pub fn set_persistence(&mut self, sink: Arc<dyn PersistenceSink>) {
        self.persistence = Some(sink);
    }

    /// Navigates to `route`, auto-saving any dirty item edits, and closes any open modal overlay.
    pub fn navigate(&mut self, route: Route) {
        if self.detail_dirty && matches!(self.route, Route::Item(_)) && self.route != route {
            self.save_active_detail();
        }
        if !matches!(self.route, Route::Item(_)) {
            self.previous_route = self.route.clone();
        }
        match (&self.route, &route) {
            (Route::Item(from), Route::Item(to)) if from != to => {
                self.viewed_back.push(from.clone());
                self.viewed_ahead.clear();
            }
            (_, Route::Item(_)) => {}
            _ => self.forget_viewed(),
        }
        self.modal = None;
        self.pile_picker_open = false;
        self.search_focused = false;
        self.library.selected_ids.clear();
        self.library.focused_card_index = None;
        if self.route != route {
            self.pictures.hold(&[]);
        }
        match &route {
            Route::Item(id) => {
                self.zoom = StageZoom::new();
                self.load_detail_buffers(id);
                if let Some(ref sink) = self.persistence {
                    sink.request_similar(id);
                    sink.request_article(id);
                }
            }
            Route::Shuffle => {
                // Coming back from an item returns to the run; this is a new one.
                let from = match &self.route {
                    Route::Shuffle => self.shuffle.from.clone(),
                    Route::Item(_) => self.previous_route.clone(),
                    other => other.clone(),
                };
                self.draw_shuffle(None);
                self.shuffle.from = from;
            }
            Route::Space(id) => {
                let (name, query_text) = self.library.space_by_id(id).map_or_else(
                    || (String::new(), String::new()),
                    |sp| (sp.name.clone(), sp.query.text.clone().unwrap_or_default()),
                );
                self.space_rename = TextEdit::new(name);
                self.space_smart_query = TextEdit::new(query_text);
                self.request_trail(id);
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

    /// Shows `id` in place of the open item, leaving what back and forward lead to.
    pub fn step_item(&mut self, id: String) {
        let back = std::mem::take(&mut self.viewed_back);
        let ahead = std::mem::take(&mut self.viewed_ahead);
        self.open_item(id);
        self.viewed_back = back;
        self.viewed_ahead = ahead;
    }

    /// Goes to the item opened before this one, or out of the item view.
    pub fn view_back(&mut self) {
        let Route::Item(current) = self.route.clone() else {
            return;
        };
        while let Some(id) = self.viewed_back.pop() {
            if self.library.card_by_id(&id).is_some() {
                self.viewed_ahead.push(current);
                self.step_item(id);
                return;
            }
        }
        self.close_item();
    }

    /// Goes forward again after going back.
    pub fn view_forward(&mut self) {
        let Route::Item(current) = self.route.clone() else {
            return;
        };
        while let Some(id) = self.viewed_ahead.pop() {
            if self.library.card_by_id(&id).is_some() {
                self.viewed_back.push(current);
                self.step_item(id);
                return;
            }
        }
    }

    fn forget_viewed(&mut self) {
        self.viewed_back.clear();
        self.viewed_ahead.clear();
    }

    /// Returns from item detail view to the previous library/space/trash route,
    /// auto-saving unsaved edits first.
    pub fn close_item(&mut self) {
        if self.detail_dirty && matches!(self.route, Route::Item(_)) {
            self.save_active_detail();
        }
        self.pictures.hold(&[]);
        self.forget_viewed();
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
        // An app may have been set up or changed since Settings was last open.
        if let Some(sink) = &self.persistence {
            sink.refresh_ai_apps();
        }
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

    /// Updates card grid density and persists the preference to SQLite.
    pub fn set_card_size(&mut self, size: CardSize) {
        self.library.card_size = size;
        if let Some(ref sink) = self.persistence {
            let value = match size {
                CardSize::Small => "small",
                CardSize::Medium => "medium",
                CardSize::Large => "large",
            };
            sink.save_setting("appearance.card_size", value);
        }
    }

    /// Updates editorial reader line measure and persists it to SQLite.
    pub fn set_reader_width(&mut self, width: ReaderWidth) {
        self.settings.reader_width = width;
        if let Some(ref sink) = self.persistence {
            let value = match width {
                ReaderWidth::Narrow => "narrow",
                ReaderWidth::Comfortable => "comfortable",
                ReaderWidth::Wide => "wide",
            };
            sink.save_setting("reader.width", value);
        }
    }

    /// Updates software update release channel and persists it to SQLite.
    pub fn set_update_channel(&mut self, channel: UpdateChannel) {
        self.settings.update_channel = channel;
        self.settings.update = None;
        if let Some(ref sink) = self.persistence {
            sink.set_update_channel(channel);
            let value = match channel {
                UpdateChannel::Stable => "stable",
                UpdateChannel::Beta => "beta",
            };
            sink.save_setting("updates.channel", value);
        }
    }

    /// Toggles launch-at-login preference and persists it to SQLite.
    pub fn toggle_launch_at_login(&mut self) {
        self.settings.launch_at_login = !self.settings.launch_at_login;
        if let Some(ref sink) = self.persistence {
            sink.save_setting(
                "general.launch_at_login",
                if self.settings.launch_at_login {
                    "true"
                } else {
                    "false"
                },
            );
        }
    }

    /// Toggles whether closing the window leaves the app in the tray.
    pub fn toggle_keep_in_tray(&mut self) {
        self.settings.keep_in_tray = !self.settings.keep_in_tray;
        if let Some(ref sink) = self.persistence {
            sink.save_setting(
                "general.keep_in_tray",
                if self.settings.keep_in_tray {
                    "true"
                } else {
                    "false"
                },
            );
        }
    }

    /// Toggles automatic desktop screenshot import and persists it to SQLite.
    pub fn toggle_auto_screenshots(&mut self) {
        self.settings.auto_capture_screenshots = !self.settings.auto_capture_screenshots;
        if let Some(ref sink) = self.persistence {
            sink.save_setting(
                "general.auto_capture_screenshots",
                if self.settings.auto_capture_screenshots {
                    "true"
                } else {
                    "false"
                },
            );
        }
    }

    /// Toggles reduced-motion override and persists it to SQLite.
    pub fn toggle_reduced_motion(&mut self) {
        self.settings.reduced_motion_override = !self.settings.reduced_motion_override;
        if let Some(ref sink) = self.persistence {
            sink.save_setting(
                "general.reduced_motion",
                if self.settings.reduced_motion_override {
                    "true"
                } else {
                    "false"
                },
            );
        }
    }

    /// Toggles local MCP server enablement and persists it to SQLite.
    pub fn toggle_mcp_enabled(&mut self) {
        self.settings.mcp_enabled = !self.settings.mcp_enabled;
        if let Some(ref sink) = self.persistence {
            sink.save_setting(
                "mcp.enabled",
                if self.settings.mcp_enabled {
                    "true"
                } else {
                    "false"
                },
            );
        }
    }

    /// Updates the active kind filter tab and resets stale keyboard card focus.
    pub fn set_kind_filter(&mut self, filter: KindFilter) {
        self.library.kind_filter = filter;
        self.library.focused_card_index = None;
        self.clear_selection();
    }

    /// Toggles granular MCP agent read access and persists it to SQLite.
    pub fn toggle_agent_read(&mut self) {
        self.settings.agent_read_enabled = !self.settings.agent_read_enabled;
        if let Some(ref sink) = self.persistence {
            sink.save_setting(
                "agent_access_read",
                if self.settings.agent_read_enabled {
                    "true"
                } else {
                    "false"
                },
            );
        }
    }

    /// Toggles granular MCP agent save access and persists it to SQLite.
    pub fn toggle_agent_save(&mut self) {
        self.settings.agent_save_enabled = !self.settings.agent_save_enabled;
        if let Some(ref sink) = self.persistence {
            sink.save_setting(
                "agent_access_save",
                if self.settings.agent_save_enabled {
                    "true"
                } else {
                    "false"
                },
            );
        }
    }

    /// Returns `(previous_item_id, next_item_id)` relative to `item_id` within the active list.
    #[must_use]
    pub fn adjacent_item_ids(&self, item_id: &str) -> (Option<String>, Option<String>) {
        let query = if self.search.text.trim_start().starts_with('>') {
            ""
        } else {
            self.search.text.as_str()
        };
        let list = match &self.previous_route {
            Route::Space(sid) => self.library.visible_cards(false, Some(sid.as_str()), query),
            Route::Trash => self.library.visible_cards(true, None, query),
            _ => self.library.visible_cards(false, None, query),
        };
        let Some(idx) = list.iter().position(|c| c.id == item_id) else {
            return (None, None);
        };
        let prev = idx
            .checked_sub(1)
            .and_then(|i| list.get(i))
            .map(|c| c.id.clone());
        let next = list.get(idx + 1).map(|c| c.id.clone());
        (prev, next)
    }

    /// Up to `limit` other active cards related to `item_id`: those closest in meaning, and
    /// until the library has answered, those sharing a Space, a kind or words in the title.
    #[must_use]
    pub fn similar_cards(&self, item_id: &str, limit: usize) -> Vec<&LibraryCard> {
        let meant: Vec<&LibraryCard> = match &self.library.similar {
            Some((id, ids)) if id == item_id => ids
                .iter()
                .filter_map(|id| self.library.card_by_id(id))
                .filter(|card| !card.archived && card.id != item_id)
                .take(limit)
                .collect(),
            _ => Vec::new(),
        };
        if !meant.is_empty() {
            return meant;
        }
        if limit == 0 {
            return Vec::new();
        }
        let Some(target) = self.library.card_by_id(item_id) else {
            return Vec::new();
        };
        let mut target_words: Vec<String> = Vec::new();
        for raw in target
            .title
            .as_deref()
            .unwrap_or("")
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() >= 4)
        {
            let lower = raw.to_ascii_lowercase();
            if !target_words.contains(&lower) {
                target_words.push(lower);
            }
        }
        let target_spaces: Vec<&HashSet<String>> = self
            .library
            .space_members
            .values()
            .filter(|members| members.contains(item_id))
            .collect();

        let mut cand_buf = String::with_capacity(if target_words.is_empty() { 0 } else { 256 });
        let mut scored: Vec<(usize, &LibraryCard)> = Vec::new();
        for cand in &self.library.cards {
            if cand.archived || cand.id == item_id {
                continue;
            }
            let mut score = 0_usize;
            if cand.kind == target.kind {
                score += 2;
            }
            for members in &target_spaces {
                if members.contains(&cand.id) {
                    score += 3;
                }
            }
            if !target_words.is_empty() {
                cand_buf.clear();
                if let Some(title) = cand.title.as_deref() {
                    cand_buf.push_str(title);
                }
                cand_buf.push(' ');
                if let Some(desc) = cand.description.as_deref() {
                    cand_buf.push_str(desc);
                }
                cand_buf.make_ascii_lowercase();
                for w in &target_words {
                    if cand_buf.contains(w.as_str()) {
                        score += 2;
                    }
                }
            }
            if score > 0 {
                scored.push((score, cand));
            }
        }

        let cmp = |a: &(usize, &LibraryCard), b: &(usize, &LibraryCard)| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.updated_at.cmp(&a.1.updated_at))
        };
        if scored.len() > limit {
            scored.select_nth_unstable_by(limit, cmp);
            scored.truncate(limit);
        }
        scored.sort_by(cmp);
        scored.into_iter().map(|(_, c)| c).collect()
    }

    /// Returns active item counts grouped by [`ItemKind`] in descending order for Settings → Library.
    #[must_use]
    pub fn kind_breakdown(&self) -> Vec<(ItemKind, usize)> {
        const KINDS: [ItemKind; 9] = [
            ItemKind::Article,
            ItemKind::Note,
            ItemKind::Quote,
            ItemKind::Image,
            ItemKind::Pdf,
            ItemKind::Book,
            ItemKind::Video,
            ItemKind::Post,
            ItemKind::File,
        ];
        let mut buckets = [0_usize; 9];
        for card in &self.library.cards {
            if card.archived {
                continue;
            }
            let idx = match ItemKind::parse_or_default(&card.kind) {
                ItemKind::Article => 0,
                ItemKind::Note => 1,
                ItemKind::Quote => 2,
                ItemKind::Image => 3,
                ItemKind::Pdf => 4,
                ItemKind::Book => 5,
                ItemKind::Video => 6,
                ItemKind::Post => 7,
                ItemKind::File => 8,
            };
            buckets[idx] += 1;
        }
        let mut counts: Vec<(ItemKind, usize)> = KINDS
            .into_iter()
            .zip(buckets)
            .filter(|(_, n)| *n > 0)
            .collect();
        counts.sort_by_key(|a| std::cmp::Reverse(a.1));
        counts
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

    pub fn toggle_automatic_updates(&mut self) {
        self.settings.automatic_updates = !self.settings.automatic_updates;
        if let Some(ref sink) = self.persistence {
            sink.set_automatic_updates(self.settings.automatic_updates);
        }
    }

    /// Downloads or installs, whichever the Updates tab is offering.
    pub fn take_update_offer(&mut self) {
        let offer = self.settings.update.as_ref().and_then(UpdateNotice::offer);
        if let (Some(sink), Some(offer)) = (&self.persistence, offer) {
            sink.start_update(&offer);
        }
    }

    /// Stops the download that is running.
    pub fn cancel_update(&mut self) {
        if let Some(ref sink) = self.persistence {
            sink.cancel_update();
        }
    }

    /// Steps card size density up (`+1`) or down (`-1`).
    pub fn step_card_size(&mut self, delta: i8) {
        let next = self.library.card_size.step(delta);
        self.set_card_size(next);
    }

    /// Takes in Ctrl with the wheel, or a pinch: a wheel notch is one size, and a pinch is
    /// one for each quarter it grows or shrinks.
    pub fn magnify_cards(&mut self, ticks: Option<f32>, delta: f32, ended: bool) {
        self.pinched += ticks.unwrap_or(delta * 4.0);
        if self.pinched.abs() >= 1.0 {
            self.step_card_size(if self.pinched > 0.0 { 1 } else { -1 });
            self.pinched = 0.0;
        }
        if ended {
            self.pinched = 0.0;
        }
    }

    /// Resets card size density to Balanced (`Medium`).
    pub fn reset_card_size(&mut self) {
        self.set_card_size(CardSize::Medium);
    }

    /// Marks the search bar as focused (and updates Blot's curious gaze).
    pub fn focus_search(&mut self) {
        self.modal = None;
        if matches!(self.route, Route::Item(_) | Route::Onboarding) {
            if self.detail_dirty && matches!(self.route, Route::Item(_)) {
                self.save_active_detail();
            }
            self.route = Route::Everything;
        }
        self.search_focused = true;
        self.sync_mascot_mood();
    }

    /// Clears search query text, focus flag, and kind filter.
    pub fn clear_search(&mut self) {
        self.search = TextEdit::new("");
        self.search_focused = false;
        self.library.kind_filter = KindFilter::All;
        self.library.focused_card_index = None;
        self.sync_mascot_mood();
    }

    /// Asks the library about new search text and takes in the answers that have arrived.
    /// True when what the grid shows may have changed.
    pub fn sync_library(&mut self) -> bool {
        let query = self.search.text.trim().to_owned();
        let searched = query != self.asked_query;
        if searched {
            // A new search starts with nothing picked. Typing a command is not a search.
            if words_of(&query) != words_of(&self.asked_query) {
                self.clear_selection();
            }
            self.asked_query.clone_from(&query);
        }
        let Some(sink) = self.persistence.clone() else {
            return false;
        };
        if searched {
            sink.request_search(&query);
        }
        let answers = sink.take_answers();
        let changed = !answers.is_empty();
        for answer in answers {
            let mut open = None;
            match answer {
                LibraryAnswer::Failed(ref message) => {
                    self.toast = Some(ToastNotice::error(message.clone()));
                }
                LibraryAnswer::Added {
                    ref card,
                    existing: true,
                    alone,
                    ..
                } => {
                    self.toast = Some(ToastNotice::info(ALREADY_SAVED));
                    open = alone.then(|| card.id.clone());
                }
                _ => {}
            }
            if let LibraryAnswer::Article { id, pictures, .. } = &answer
                && matches!(&self.route, Route::Item(open) if open == id)
            {
                self.pictures.hold(pictures);
            }
            self.library.take_answer(answer);
            if let Some(id) = open {
                self.open_item(id);
            }
        }
        if changed {
            self.drop_hidden_picks();
        }
        changed
    }

    /// Unpicks the cards the grid no longer shows, so nothing acts on a card out of sight.
    pub(super) fn drop_hidden_picks(&mut self) {
        if self.library.selected_ids.is_empty()
            || !matches!(
                self.route,
                Route::Everything | Route::Space(_) | Route::Trash
            )
        {
            return;
        }
        let shown: HashSet<String> = self
            .current_visible_cards()
            .into_iter()
            .map(|card| card.id.clone())
            .collect();
        self.library.selected_ids.retain(|id| shown.contains(id));
    }

    /// Saves dropped files; their cards arrive as the library takes them in.
    pub fn add_files(&mut self, files: &[std::path::PathBuf]) {
        if let Some(ref sink) = self.persistence {
            sink.add_files(files, self.active_regular_space_id());
        } else {
            self.toast = Some(ToastNotice::error("No local library to add files to."));
        }
    }

    /// Asks again what a Trail holds; a Pile's members are already loaded.
    pub(super) fn request_trail(&self, space_id: &str) {
        if let Some(ref sink) = self.persistence
            && self
                .library
                .space_by_id(space_id)
                .is_some_and(|space| space.kind == SpaceKind::Smart)
        {
            sink.request_trail(space_id);
        }
    }

    /// Returns the cards visible in the current scope (`Everything`, `Space`, or `Trash`).
    #[must_use]
    pub fn current_visible_cards(&self) -> Vec<&LibraryCard> {
        let query = if self.search.text.trim_start().starts_with('>') {
            ""
        } else {
            self.search.text.as_str()
        };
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
        self.pile_picker_open = false;
        self.library.selected_ids.clear();
    }

    /// Toggles selection of a single card id.
    pub fn toggle_select(&mut self, id: &str) {
        self.pick_anchor = Some(id.to_owned());
        if !self.library.selected_ids.remove(id) {
            self.library.selected_ids.insert(id.to_owned());
        }
    }

    /// Picks every card from the last one picked to `id`, in the grid's order.
    pub fn select_through(&mut self, id: &str) {
        let shown: Vec<String> = self
            .current_visible_cards()
            .into_iter()
            .map(|card| card.id.clone())
            .collect();
        let at = |wanted: &str| shown.iter().position(|shown| shown == wanted);
        let anchor = self
            .pick_anchor
            .as_deref()
            .filter(|anchor| self.library.selected_ids.contains(*anchor))
            .and_then(at);
        let (Some(from), Some(to)) = (anchor, at(id)) else {
            self.toggle_select(id);
            return;
        };
        let range = shown[from.min(to)..=from.max(to)].iter().cloned();
        self.library.selected_ids.extend(range);
    }

    /// The card the arrow keys are on.
    #[must_use]
    pub fn focused_card_id(&self) -> Option<String> {
        let idx = self.library.focused_card_index?;
        self.current_visible_cards().get(idx).map(|c| c.id.clone())
    }

    /// Opens the currently keyboard-focused card in Item Detail.
    pub fn open_focused_card(&mut self) -> bool {
        let Some(id) = self.focused_card_id() else {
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
        self.open_quick_preview(&id);
        true
    }

    /// Previews the card `id` over the grid, leaving the arrows on it.
    pub fn open_quick_preview(&mut self, id: &str) {
        self.library.focused_card_index = self
            .current_visible_cards()
            .iter()
            .position(|card| card.id == id);
        self.load_detail_buffers(id);
        self.modal = Some(ModalKind::QuickPreview(id.to_owned()));
    }

    /// Moves the quick preview `delta` cards along the grid, stopping at its ends.
    pub fn step_quick_preview(&mut self, delta: isize) {
        let Some(ModalKind::QuickPreview(shown)) = &self.modal else {
            return;
        };
        let cards = self.current_visible_cards();
        let next = cards
            .iter()
            .position(|card| &card.id == shown)
            .and_then(|at| at.checked_add_signed(delta))
            .and_then(|at| cards.get(at).map(|card| (at, card.id.clone())));
        if let Some((at, id)) = next {
            // Closing leaves the keyboard on the card last looked at.
            self.library.focused_card_index = Some(at);
            self.load_detail_buffers(&id);
            self.modal = Some(ModalKind::QuickPreview(id));
        }
    }
}

/// The words `query` looks for; a `>` command looks for none.
fn words_of(query: &str) -> &str {
    if query.starts_with('>') { "" } else { query }
}

pub(super) fn now_epoch_ms() -> i64 {
    inkling_core::now_millis()
}
