//! Native `ConnectRPC` signaling relay implementing `dev.getinkling.v1.SignalService`
//! and `grpc.health.v1.Health` on `Axum` 0.8.

#![allow(refining_impl_trait, clippy::unused_async_trait_impl)]

use axum::Router;
use connectrpc::{
    ConnectError, ErrorCode, InboundStream, RequestContext, Response, Router as ConnectRouter,
    ServiceStream,
};
use futures_util::{Stream, StreamExt};
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_proto::dev::getinkling::v1::SignalServiceExt;
use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;

/// Maximum concurrent signaling rooms retained in memory.
pub const MAX_ROOMS: usize = 4_096;
/// Maximum concurrent peers allowed inside a single signaling room.
pub const MAX_PEERS_PER_ROOM: usize = 32;
/// Maximum JSON payload byte length allowed per signaling frame (64 KiB).
pub const MAX_SIGNAL_PAYLOAD_BYTES: usize = 64 * 1024;
/// Maximum byte length allowed for a peer identifier.
pub const MAX_PEER_ID_BYTES: usize = 128;
const ROOM_CHANNEL_CAPACITY: usize = 64;
const SIGNAL_SERVICE_NAME: &str = "dev.getinkling.v1.SignalService";

#[derive(Debug, Clone)]
pub struct SignalState {
    rooms: Arc<Mutex<HashMap<String, broadcast::Sender<pb::RelayResponse>>>>,
    max_rooms: usize,
    max_peers_per_room: usize,
    max_payload_bytes: usize,
}

impl Default for SignalState {
    fn default() -> Self {
        Self::with_limits(MAX_ROOMS, MAX_PEERS_PER_ROOM, MAX_SIGNAL_PAYLOAD_BYTES)
    }
}

/// Active peer subscription that automatically evicts the room entry when the last peer drops.
#[derive(Debug)]
pub struct RoomSubscription {
    tx: broadcast::Sender<pb::RelayResponse>,
    rx: Option<broadcast::Receiver<pb::RelayResponse>>,
    state: SignalState,
    room_id: String,
}

impl RoomSubscription {
    #[must_use]
    pub fn sender(&self) -> &broadcast::Sender<pb::RelayResponse> {
        &self.tx
    }

    fn into_relay_stream(mut self) -> RoomRelayStream {
        let rx = self.rx.take().expect("subscription receiver present");
        let state = self.state.clone();
        let room_id = std::mem::take(&mut self.room_id);
        RoomRelayStream {
            inner: Some(BroadcastStream::new(rx)),
            state,
            room_id,
        }
    }
}

impl Drop for RoomSubscription {
    fn drop(&mut self) {
        if let Some(rx) = self.rx.take() {
            drop(rx);
            let _ = self.state.cleanup_room_if_empty(&self.room_id);
        }
    }
}

struct RoomRelayStream {
    inner: Option<BroadcastStream<pb::RelayResponse>>,
    state: SignalState,
    room_id: String,
}

impl Stream for RoomRelayStream {
    type Item = Result<pb::RelayResponse, ConnectError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        loop {
            let Some(stream) = self.inner.as_mut() else {
                return Poll::Ready(None);
            };
            match Pin::new(stream).poll_next(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Some(Ok(msg))) => return Poll::Ready(Some(Ok(msg))),
                Poll::Ready(Some(Err(_))) => {}
                Poll::Ready(None) => return Poll::Ready(None),
            }
        }
    }
}

impl Drop for RoomRelayStream {
    fn drop(&mut self) {
        drop(self.inner.take());
        let _ = self.state.cleanup_room_if_empty(&self.room_id);
    }
}

#[must_use]
fn is_valid_room_id(room_id: &str) -> bool {
    !room_id.is_empty()
        && room_id.len() <= 128
        && room_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl SignalState {
    /// Creates a signaling relay state with explicit anti-DoS room, peer, and payload limits.
    #[must_use]
    pub fn with_limits(
        max_rooms: usize,
        max_peers_per_room: usize,
        max_payload_bytes: usize,
    ) -> Self {
        Self {
            rooms: Arc::new(Mutex::new(HashMap::new())),
            max_rooms: max_rooms.max(1),
            max_peers_per_room: max_peers_per_room.max(1),
            max_payload_bytes,
        }
    }

    /// Validates signaling peer identifier and JSON payload against `DoS` length caps.
    #[must_use]
    pub fn validate_signal_frame(&self, peer_id: &str, payload_json: &str) -> bool {
        peer_id.len() <= MAX_PEER_ID_BYTES && payload_json.len() <= self.max_payload_bytes
    }

    #[must_use]
    pub fn join_room(&self, room_id: &str) -> Option<broadcast::Sender<pb::RelayResponse>> {
        if !is_valid_room_id(room_id) {
            return None;
        }
        let mut guard = self.rooms.lock().ok()?;
        if let Some(existing) = guard.get(room_id) {
            return Some(existing.clone());
        }
        if guard.len() >= self.max_rooms {
            guard.retain(|_, tx| tx.receiver_count() > 0);
            if guard.len() >= self.max_rooms {
                return None;
            }
        }
        let (tx, _) = broadcast::channel(ROOM_CHANNEL_CAPACITY);
        guard.insert(room_id.to_owned(), tx.clone());
        Some(tx)
    }

    /// Joins `room_id` and returns a [`RoomSubscription`] that enforces the per-room peer
    /// cap atomically and removes the room entry when the last subscriber disconnects.
    #[must_use]
    pub fn subscribe_room(&self, room_id: &str) -> Option<RoomSubscription> {
        if !is_valid_room_id(room_id) {
            return None;
        }
        let mut guard = self.rooms.lock().ok()?;
        let tx = if let Some(existing) = guard.get(room_id) {
            if existing.receiver_count() >= self.max_peers_per_room {
                return None;
            }
            existing.clone()
        } else {
            if guard.len() >= self.max_rooms {
                guard.retain(|_, tx| tx.receiver_count() > 0);
                if guard.len() >= self.max_rooms {
                    return None;
                }
            }
            let (tx, _) = broadcast::channel(ROOM_CHANNEL_CAPACITY);
            guard.insert(room_id.to_owned(), tx.clone());
            tx
        };
        let rx = tx.subscribe();
        drop(guard);
        Some(RoomSubscription {
            tx,
            rx: Some(rx),
            state: self.clone(),
            room_id: room_id.to_owned(),
        })
    }

    /// Removes `room_id` from the room table if it currently has zero subscribers.
    pub fn cleanup_room_if_empty(&self, room_id: &str) -> bool {
        let Ok(mut guard) = self.rooms.lock() else {
            return false;
        };
        let is_empty = guard
            .get(room_id)
            .is_some_and(|tx| tx.receiver_count() == 0);
        if is_empty {
            let _ = guard.remove(room_id);
            return true;
        }
        false
    }

    /// Prunes every room entry that no longer has active subscribers.
    pub fn prune_empty_rooms(&self) -> usize {
        let Ok(mut guard) = self.rooms.lock() else {
            return 0;
        };
        let before = guard.len();
        guard.retain(|_, tx| tx.receiver_count() > 0);
        before.saturating_sub(guard.len())
    }

    /// Returns the total number of entries currently stored in the internal room map.
    #[must_use]
    pub fn room_map_len(&self) -> usize {
        self.rooms.lock().map_or(0, |guard| guard.len())
    }

    #[must_use]
    pub fn active_room_count(&self) -> usize {
        self.rooms.lock().map_or(0, |guard| {
            guard.values().filter(|tx| tx.receiver_count() > 0).count()
        })
    }
}

impl pb::SignalService for SignalState {
    async fn relay(
        &self,
        _ctx: RequestContext,
        mut requests: InboundStream<pb::RelayRequest>,
    ) -> connectrpc::ServiceResult<ServiceStream<pb::RelayResponse>> {
        let Some(first_res) = requests.next().await else {
            return Err(ConnectError::new(
                ErrorCode::InvalidArgument,
                "initial signal frame required",
            ));
        };
        let first = first_res?.to_owned_message();
        if !is_valid_room_id(&first.room_id) {
            return Err(ConnectError::new(
                ErrorCode::InvalidArgument,
                "invalid room_id",
            ));
        }
        if !self.validate_signal_frame(&first.peer_id, &first.payload_json) {
            return Err(ConnectError::new(
                ErrorCode::InvalidArgument,
                "signal payload exceeds size limit",
            ));
        }
        let room_id = first.room_id.clone();
        let sub = self.subscribe_room(&room_id).ok_or_else(|| {
            ConnectError::new(
                ErrorCode::ResourceExhausted,
                "room or peer capacity exceeded",
            )
        })?;
        let tx = sub.sender().clone();
        let _ = tx.send(pb::RelayResponse {
            room_id: first.room_id,
            peer_id: first.peer_id,
            payload_json: first.payload_json,
            ..Default::default()
        });

        let state = self.clone();
        tokio::spawn(async move {
            while let Some(Ok(frame)) = requests.next().await {
                let msg = frame.to_owned_message();
                if msg.room_id == room_id
                    && state.validate_signal_frame(&msg.peer_id, &msg.payload_json)
                {
                    let _ = tx.send(pb::RelayResponse {
                        room_id: msg.room_id,
                        peer_id: msg.peer_id,
                        payload_json: msg.payload_json,
                        ..Default::default()
                    });
                }
            }
            let _ = state.cleanup_room_if_empty(&room_id);
        });

        Response::ok(Box::pin(sub.into_relay_stream()) as ServiceStream<pb::RelayResponse>)
    }
}

pub fn build_signal_router(state: SignalState) -> Router {
    let connect = Arc::new(state).register(ConnectRouter::new());
    let (connect, _health) = connectrpc_health::install_static(connect, [SIGNAL_SERVICE_NAME]);
    Router::new().fallback_service(connect.into_axum_service())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use tower::ServiceExt;

    #[tokio::test]
    async fn connectrpc_health_reports_signal_service_serving() {
        let app = build_signal_router(SignalState::default());
        let resp = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/grpc.health.v1.Health/Check")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"service":"dev.getinkling.v1.SignalService"}"#,
                    ))
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[test]
    fn rejects_invalid_room_identifiers() {
        let state = SignalState::default();
        assert!(state.join_room("valid_room-123").is_some());
        assert!(state.join_room("../bad").is_none());
        assert!(state.join_room("").is_none());
    }

    #[test]
    fn active_room_count_tracks_subscribers() {
        let state = SignalState::default();
        let tx = state.join_room("room-a").expect("room");
        assert_eq!(state.active_room_count(), 0);
        let _rx = tx.subscribe();
        assert_eq!(state.active_room_count(), 1);
    }

    #[test]
    fn cleans_up_empty_room_entry_automatically_when_last_peer_disconnects() {
        let state = SignalState::default();
        let peer_a = state.subscribe_room("room-ephemeral").expect("peer a");
        let peer_b = state.subscribe_room("room-ephemeral").expect("peer b");
        assert_eq!(state.room_map_len(), 1);
        assert_eq!(state.active_room_count(), 1);

        drop(peer_a);
        assert_eq!(state.room_map_len(), 1);
        assert_eq!(state.active_room_count(), 1);

        drop(peer_b);
        assert_eq!(state.room_map_len(), 0);
        assert_eq!(state.active_room_count(), 0);
    }

    #[test]
    fn into_relay_stream_transfers_room_ownership_and_cleans_up_on_drop() {
        let state = SignalState::default();
        let sub = state.subscribe_room("room-stream").expect("sub");
        assert_eq!(state.room_map_len(), 1);
        let stream = sub.into_relay_stream();
        assert_eq!(state.room_map_len(), 1);
        assert_eq!(state.active_room_count(), 1);

        drop(stream);
        assert_eq!(state.room_map_len(), 0);
        assert_eq!(state.active_room_count(), 0);
    }

    #[test]
    fn enforces_room_cap_per_room_peer_limit_and_payload_size_limit() {
        let state = SignalState::with_limits(2, 2, 128);

        let r1_p1 = state.subscribe_room("room-1").expect("r1 p1");
        let _r1_p2 = state.subscribe_room("room-1").expect("r1 p2");
        assert!(state.subscribe_room("room-1").is_none());

        let _r2_p1 = state.subscribe_room("room-2").expect("r2 p1");
        assert!(state.subscribe_room("room-3").is_none());

        drop(r1_p1);
        assert!(state.subscribe_room("room-1").is_some());

        assert!(state.validate_signal_frame("peer-1", r#"{"type":"offer"}"#));
        assert!(!state.validate_signal_frame("peer-1", &"x".repeat(129)));
        assert!(!state.validate_signal_frame(&"p".repeat(MAX_PEER_ID_BYTES + 1), "{}"));
    }
}
