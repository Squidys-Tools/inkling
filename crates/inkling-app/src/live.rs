//! Tells the open window what the embedded backend changes: saves from the browser extension
//! and other programs, what background jobs add to them, and a browser asking to connect.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use inkling_app_state::backend::{SpaceSnapshot, snapshot_from_db, snapshot_spaces};
use inkling_app_state::state::{BackendEvent, FeedSender, ItemUpdate};
use inkling_db::LibraryDb;
use inkling_protocol::LibraryChange;
use inkling_server::extension::ExtensionAccess;
use tokio::sync::broadcast::{self, error::RecvError, error::TryRecvError};

/// A save and its jobs announce themselves several times in a moment; read them once.
const SETTLE: Duration = Duration::from_millis(50);
/// How often a connect request the browser gave up on is looked for.
const EXPIRY_CHECK: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Batch {
    items: Vec<String>,
    seen_items: HashSet<String>,
    removed: Vec<String>,
    seen_removed: HashSet<String>,
    spaces: bool,
    everything: bool,
    jobs: bool,
}

impl Batch {
    /// `None` stands for changes that were missed.
    fn add(&mut self, change: Option<LibraryChange>) {
        match change {
            Some(LibraryChange::ItemsChanged { ids }) => {
                self.spaces = true;
                self.changed(ids);
            }
            Some(LibraryChange::JobsChanged { item_ids }) => {
                self.jobs = true;
                self.changed(item_ids);
            }
            Some(LibraryChange::ItemsRemoved { ids }) => {
                self.spaces = true;
                self.record_removed(ids);
            }
            Some(LibraryChange::SpacesChanged {}) => self.spaces = true,
            Some(LibraryChange::SearchIndexReady {}) => {}
            Some(LibraryChange::LibraryReplaced {}) | None => self.everything = true,
        }
    }

    fn changed(&mut self, ids: Vec<String>) {
        for id in ids {
            if self.seen_items.insert(id.clone()) {
                self.items.push(id);
            }
        }
    }

    fn record_removed(&mut self, ids: Vec<String>) {
        for id in ids {
            if self.seen_removed.insert(id.clone()) {
                self.removed.push(id);
            }
        }
    }

    async fn read(mut self, db: &LibraryDb) -> Result<Vec<BackendEvent>, String> {
        let mut events = Vec::new();
        if self.jobs || self.everything {
            let busy = db.busy_jobs().await.map_err(|err| err.to_string())?;
            events.push(BackendEvent::Jobs(
                usize::try_from(busy).unwrap_or(usize::MAX),
            ));
        }
        if self.everything {
            let store = snapshot_from_db(db).await?;
            events.push(BackendEvent::Replaced(Box::new(store)));
            return Ok(events);
        }
        if !self.items.is_empty() {
            let mut cards: HashMap<_, _> = db
                .cards_by_id(&self.items)
                .await
                .map_err(|err| err.to_string())?
                .into_iter()
                .map(|card| (card.id.clone(), card))
                .collect();
            let mut updates = Vec::new();
            for id in self.items {
                let Some(card) = cards.remove(&id) else {
                    self.removed.push(id);
                    continue;
                };
                let record = db.get_item(&id).await.map_err(|err| err.to_string())?;
                let (body, note) = record.map_or_else(Default::default, |record| {
                    (record.detail.body, record.detail.note)
                });
                updates.push(ItemUpdate { card, body, note });
            }
            events.push(BackendEvent::Items(updates));
        }
        if !self.removed.is_empty() {
            events.push(BackendEvent::Removed(self.removed));
        }
        if self.spaces {
            let SpaceSnapshot {
                spaces,
                members,
                excluded,
            } = snapshot_spaces(db).await?;
            events.push(BackendEvent::Spaces {
                spaces,
                members,
                excluded,
            });
        }
        Ok(events)
    }
}

pub(crate) async fn follow_library(
    db: LibraryDb,
    mut changes: broadcast::Receiver<LibraryChange>,
    feed: FeedSender,
) {
    loop {
        let first = match changes.recv().await {
            Ok(change) => Some(change),
            Err(RecvError::Lagged(_)) => None,
            Err(RecvError::Closed) => return,
        };
        tokio::time::sleep(SETTLE).await;
        let mut batch = Batch::default();
        batch.add(first);
        loop {
            match changes.try_recv() {
                Ok(change) => batch.add(Some(change)),
                Err(TryRecvError::Lagged(_)) => batch.add(None),
                Err(TryRecvError::Empty | TryRecvError::Closed) => break,
            }
        }
        match batch.read(&db).await {
            Ok(events) => {
                for event in events {
                    if !feed.send(event) {
                        return;
                    }
                }
            }
            Err(error) => tracing::warn!(%error, "could not read what changed in the library"),
        }
    }
}

pub(crate) async fn follow_browser(access: Arc<ExtensionAccess>, feed: FeedSender) {
    let mut pending = access.watch_pending();
    pending.mark_changed();
    let mut check = tokio::time::interval(EXPIRY_CHECK);
    loop {
        tokio::select! {
            changed = pending.changed() => {
                if changed.is_err() {
                    return;
                }
                let request = pending.borrow_and_update().clone();
                let connected = access.is_connected();
                if !feed.send(BackendEvent::Browser { request, connected }) {
                    return;
                }
            }
            _ = check.tick() => access.expire_abandoned(),
        }
    }
}
