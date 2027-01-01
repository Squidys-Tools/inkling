//! Native `ConnectRPC` implementation of `dev.getinkling.v1.LibraryService`,
//! split into item handlers, space handlers, operations, watch stream, and trait dispatch.

mod items;
mod ops;
mod service;
mod spaces;
mod watch;

#[cfg(test)]
mod tests;

use crate::services::convert::pb_card;
use crate::state::AppState;
use connectrpc::{ConnectError, ErrorCode};
use inkling_proto::dev::getinkling::v1 as pb;
use serde_json::{Map, Value};

#[cfg(test)]
use watch::{watch_changes_stream, watch_changes_stream_bounded};

/// Maximum number of item or entity IDs permitted in a single `ConnectRPC` batch call.
pub const MAX_BATCH_IDS: usize = 500;
/// Maximum byte length permitted for an individual entity ID in batch calls.
const MAX_ID_BYTES: usize = 256;

#[derive(Debug, Clone)]
pub struct LibraryServiceImpl {
    pub(super) state: AppState,
}

impl LibraryServiceImpl {
    #[must_use]
    pub const fn new(state: AppState) -> Self {
        Self { state }
    }
}

pub(super) fn validate_batch_ids(ids: &[String], field: &str) -> Result<(), ConnectError> {
    if ids.len() > MAX_BATCH_IDS {
        return Err(ConnectError::new(
            ErrorCode::InvalidArgument,
            format!("{field} exceeds maximum batch size of {MAX_BATCH_IDS}"),
        ));
    }
    if ids.iter().any(|id| id.len() > MAX_ID_BYTES) {
        return Err(ConnectError::new(
            ErrorCode::InvalidArgument,
            format!("{field} contains an ID exceeding {MAX_ID_BYTES} bytes"),
        ));
    }
    Ok(())
}

pub(super) fn convert_cards_to_pb(
    cards: Vec<inkling_protocol::LibraryCard>,
) -> Vec<pb::LibraryCard> {
    let mut out = Vec::with_capacity(cards.len());
    for card in cards {
        out.push(pb_card(card));
    }
    out
}

pub(super) fn collect_archived_cards_and_ids(
    moved: Vec<inkling_protocol::LibraryCard>,
) -> (Vec<String>, Vec<pb::LibraryCard>) {
    let mut changed = Vec::with_capacity(moved.len());
    let mut cards = Vec::with_capacity(moved.len());
    for card in moved {
        changed.push(card.id.clone());
        cards.push(pb_card(card));
    }
    (changed, cards)
}

pub(super) fn parse_optional_map(raw: Option<String>) -> Option<Map<String, Value>> {
    raw.and_then(|s| serde_json::from_str::<Map<String, Value>>(&s).ok())
}
