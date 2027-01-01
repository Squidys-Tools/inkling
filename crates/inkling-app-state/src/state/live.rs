//! What changes under the window while it is open: saves from the browser extension and other
//! programs, what background jobs add to them, and a browser asking to connect.
//!
//! The backend sends [`BackendEvent`]s from its own threads and wakes the window, which applies
//! them on its next frame.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock, mpsc};

use inkling_protocol::{LibraryCard, Space, SpaceKind};
use rune::{TextEdit, Waker};

use super::{AiApp, AiApps, InklingApp, LibraryStore, Route, ToastNotice};

/// A saved item as the backend now holds it.
#[derive(Debug, Clone)]
pub struct ItemUpdate {
    pub card: LibraryCard,
    pub body: String,
    pub note: String,
}

#[derive(Debug)]
pub enum BackendEvent {
    /// Items that are new or have changed.
    Items(Vec<ItemUpdate>),
    Removed(Vec<String>),
    /// How many background jobs are being worked through.
    Jobs(usize),
    Spaces {
        spaces: Vec<Space>,
        members: HashMap<String, HashSet<String>>,
        excluded: HashMap<String, HashSet<String>>,
    },
    /// Everything was replaced, or too much changed to follow one item at a time.
    Replaced(Box<LibraryStore>),
    /// Where the browser extension stands: the request waiting for an answer, if any.
    Browser {
        request: Option<String>,
        connected: bool,
    },
    /// An `inkling://` link was taken in.
    Link(LinkTarget),
    /// Something the person asked for could not be done.
    Problem(String),
    /// Whether the system will really open the app at login.
    LoginItem(bool),
    /// Which AI apps have inkling, and what to say about the last change.
    AiApps {
        connected: Vec<AiApp>,
        command: Option<String>,
        said: Option<Result<String, String>>,
    },
}

/// What the window shows for a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    /// Something new was saved; the view stays where it is.
    Saved,
    /// An item the link names, or one it carried that the library already held.
    Item(String),
    Space(String),
    Search(Option<String>),
}

/// The backend's end of the feed.
#[derive(Clone)]
pub struct FeedSender {
    events: mpsc::Sender<BackendEvent>,
    waker: Arc<OnceLock<Waker>>,
}

impl std::fmt::Debug for FeedSender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FeedSender").finish_non_exhaustive()
    }
}

impl FeedSender {
    /// Returns `false` once the window has gone.
    pub fn send(&self, event: BackendEvent) -> bool {
        if self.events.send(event).is_err() {
            return false;
        }
        if let Some(wake) = self.waker.get() {
            wake();
        }
        true
    }
}

/// The window's end of the feed.
pub struct BackendFeed {
    events: Mutex<mpsc::Receiver<BackendEvent>>,
    waker: Arc<OnceLock<Waker>>,
}

impl std::fmt::Debug for BackendFeed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BackendFeed").finish_non_exhaustive()
    }
}

impl BackendFeed {
    #[must_use]
    pub fn channel() -> (FeedSender, Self) {
        let (events, receiver) = mpsc::channel();
        let waker = Arc::new(OnceLock::new());
        (
            FeedSender {
                events,
                waker: Arc::clone(&waker),
            },
            Self {
                events: Mutex::new(receiver),
                waker,
            },
        )
    }

    /// Lets the backend ask the window for a frame.
    pub fn set_waker(&self, waker: Waker) {
        let _ = self.waker.set(waker);
    }

    fn next(&self) -> Option<BackendEvent> {
        self.events.lock().ok()?.try_recv().ok()
    }
}

impl InklingApp {
    /// Applies everything the backend has sent. Returns `true` when something changed.
    pub fn apply_backend_events(&mut self) -> bool {
        let mut changed = false;
        let mut library_changed = false;
        while let Some(event) = self.feed.as_ref().and_then(BackendFeed::next) {
            library_changed |= matches!(
                event,
                BackendEvent::Items(_)
                    | BackendEvent::Removed(_)
                    | BackendEvent::Spaces { .. }
                    | BackendEvent::Replaced(_)
            );
            self.apply_backend_event(event);
            changed = true;
        }
        if library_changed {
            self.refresh_trails();
        }
        changed
    }

    /// What a Trail holds is found by search, so it is asked again when the library changes.
    fn refresh_trails(&self) {
        for space in &self.library.spaces {
            if space.kind == SpaceKind::Smart {
                self.request_trail(&space.id);
            }
        }
    }

    pub fn apply_backend_event(&mut self, event: BackendEvent) {
        match event {
            BackendEvent::Items(updates) => {
                for update in updates {
                    self.apply_item(update);
                }
            }
            BackendEvent::Jobs(busy) => {
                self.library.active_jobs = busy;
                self.sync_mascot_mood();
            }
            BackendEvent::Removed(ids) => {
                if ids.is_empty() {
                    return;
                }
                let removed: HashSet<&str> = ids.iter().map(String::as_str).collect();
                self.library
                    .cards
                    .retain(|card| !removed.contains(card.id.as_str()));
                for id in &ids {
                    self.library.bodies.remove(id);
                    self.library.notes.remove(id);
                    self.library.articles.remove(id);
                    self.library.imports.remove(id);
                    self.library.selected_ids.remove(id);
                }
                if matches!(&self.route, Route::Item(open) if removed.contains(open.as_str())) {
                    self.close_item();
                }
            }
            BackendEvent::Spaces {
                spaces,
                members,
                excluded,
            } => {
                self.library.spaces = spaces;
                self.library.space_members = members;
                self.library.trail_exclusions = excluded;
            }
            BackendEvent::Replaced(store) => {
                self.library.cards = store.cards;
                self.library.bodies = store.bodies;
                self.library.notes = store.notes;
                self.library.articles = store.articles;
                self.library.imports = store.imports;
                self.library.spaces = store.spaces;
                self.library.space_members = store.space_members;
                self.library.trail_exclusions = store.trail_exclusions;
                self.library.selected_ids.clear();
                self.library.focused_card_index = None;
                if let Route::Item(open) = &self.route
                    && self.library.card_by_id(open).is_none()
                {
                    self.close_item();
                }
            }
            BackendEvent::Browser { request, connected } => {
                self.pairing_request = request;
                self.settings.extension_connected = connected;
            }
            BackendEvent::Link(target) => self.show_link(target),
            BackendEvent::Problem(message) => {
                self.toast = Some(ToastNotice::error(message));
            }
            BackendEvent::LoginItem(on) => self.settings.launch_at_login = on,
            BackendEvent::AiApps {
                connected,
                command,
                said,
            } => {
                self.settings.ai_apps = Some(AiApps { connected, command });
                match said {
                    Some(Ok(message)) => self.toast = Some(ToastNotice::info(message)),
                    Some(Err(message)) => self.toast = Some(ToastNotice::error(message)),
                    None => {}
                }
            }
        }
    }

    fn show_link(&mut self, target: LinkTarget) {
        match target {
            LinkTarget::Saved => self.toast = Some(ToastNotice::info("Saved.")),
            LinkTarget::Item(id) if self.library.card_by_id(&id).is_some() => self.open_item(id),
            LinkTarget::Space(id) if self.library.space_by_id(&id).is_some() => {
                self.navigate(Route::Space(id));
            }
            LinkTarget::Item(_) | LinkTarget::Space(_) => {
                self.toast = Some(ToastNotice::error(
                    "What that link points to isn't in your library.",
                ));
            }
            LinkTarget::Search(query) => {
                self.navigate(Route::Everything);
                if let Some(query) = query {
                    self.search = TextEdit::new(query);
                }
                self.focus_search();
            }
        }
    }

    /// Takes in an `inkling://` link the system handed the app.
    pub fn open_link(&mut self, url: &str) {
        if let Some(sink) = &self.persistence {
            sink.open_link(url);
        }
    }

    fn apply_item(&mut self, update: ItemUpdate) {
        let ItemUpdate { card, body, note } = update;
        let id = card.id.clone();
        if card.has_article_content && !body.is_empty() {
            self.library.articles.insert(id.clone(), body.clone());
        } else {
            self.library.articles.remove(&id);
        }
        self.library.bodies.insert(id.clone(), body);
        self.library.notes.insert(id.clone(), note);
        match self.library.cards.iter_mut().find(|held| held.id == id) {
            Some(held) => *held = card,
            None => self.library.cards.insert(0, card),
        }
        // What was read may have changed the article's shape too.
        if matches!(&self.route, Route::Item(open) if *open == id)
            && let Some(sink) = &self.persistence
        {
            sink.request_article(&id);
        }
        // An open item shows what arrived, unless the person is in the middle of editing it.
        if !self.detail_dirty && matches!(&self.route, Route::Item(open) if *open == id) {
            self.refresh_detail_buffers(&id);
        }
    }

    /// Tells the backend when the screenshot auto-import setting is on or off, once at start
    /// and again on each change.
    pub fn sync_screenshot_import(&mut self) {
        let enabled = self.settings.auto_capture_screenshots;
        if self.screenshot_import == Some(enabled) {
            return;
        }
        if let Some(sink) = &self.persistence {
            sink.set_screenshot_import(enabled);
            self.screenshot_import = Some(enabled);
        }
    }

    /// Add → Screenshot. The window hides while the person chooses; the card arrives through
    /// the feed like any other save.
    pub fn take_screenshot(&mut self) {
        self.modal = None;
        let space = match &self.route {
            Route::Space(id) => Some(id.clone()),
            _ => None,
        };
        let asked = self.persistence.as_ref().map_or_else(
            || Err("Screenshots need the desktop app.".to_owned()),
            |sink| sink.take_screenshot(space.as_deref()),
        );
        if let Err(message) = asked {
            self.apply_backend_event(BackendEvent::Problem(message));
        }
    }

    /// The person's answer to a browser asking to connect.
    pub fn answer_pairing(&mut self, allow: bool) {
        let Some(request) = self.pairing_request.take() else {
            return;
        };
        let Some(sink) = self.persistence.clone() else {
            return;
        };
        match sink.answer_pairing(&request, allow) {
            Ok(true) if allow => {
                self.toast = Some(ToastNotice::info("Browser connected."));
            }
            Ok(true) => {}
            Ok(false) => {
                self.toast = Some(ToastNotice::error(
                    "That request had ended. Press Connect in the browser again.",
                ));
            }
            Err(message) => {
                self.pairing_request = Some(request);
                self.toast = Some(ToastNotice::error(message));
            }
        }
    }

    /// Makes every connected browser ask again.
    pub fn disconnect_browsers(&mut self) {
        let Some(sink) = self.persistence.clone() else {
            return;
        };
        self.toast = Some(match sink.disconnect_browsers() {
            Ok(()) => {
                self.settings.extension_connected = false;
                ToastNotice::info("Disconnected every browser.")
            }
            Err(message) => ToastNotice::error(message),
        });
    }
}
