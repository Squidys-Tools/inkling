//! Native `ConnectRPC` signaling relay implementing `dev.getinkling.v1.SignalService`
//! and `grpc.health.v1.Health` on `Axum` 0.8.

#![allow(refining_impl_trait, clippy::unused_async_trait_impl)]

use axum::Router;
use connectrpc::{
    ConnectError, ErrorCode, InboundStream, RequestContext, Response, Router as ConnectRouter,
    ServiceStream,
};
use futures_util::StreamExt;
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_proto::dev::getinkling::v1::SignalServiceExt;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;

const MAX_ROOMS: usize = 4_096;
const ROOM_CHANNEL_CAPACITY: usize = 64;

#[derive(Debug, Clone, Default)]
pub struct SignalState {
    rooms: Arc<Mutex<HashMap<String, broadcast::Sender<pb::RelayResponse>>>>,
}

impl SignalState {
    #[must_use]
    pub fn join_room(&self, room_id: &str) -> Option<broadcast::Sender<pb::RelayResponse>> {
        if room_id.is_empty()
            || room_id.len() > 128
            || !room_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return None;
        }
        let mut guard = self.rooms.lock().ok()?;
        guard.retain(|_, tx| tx.receiver_count() > 0);
        if let Some(existing) = guard.get(room_id) {
            return Some(existing.clone());
        }
        if guard.len() >= MAX_ROOMS {
            return None;
        }
        let (tx, _) = broadcast::channel(ROOM_CHANNEL_CAPACITY);
        guard.insert(room_id.to_owned(), tx.clone());
        Some(tx)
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
        let room_id = first.room_id.clone();
        let tx = self
            .join_room(&room_id)
            .ok_or_else(|| ConnectError::new(ErrorCode::InvalidArgument, "invalid room_id"))?;
        let rx = tx.subscribe();
        let _ = tx.send(pb::RelayResponse {
            room_id: first.room_id,
            peer_id: first.peer_id,
            payload_json: first.payload_json,
            ..Default::default()
        });

        let tx_in = tx.clone();
        tokio::spawn(async move {
            while let Some(Ok(frame)) = requests.next().await {
                let msg = frame.to_owned_message();
                if msg.room_id == room_id {
                    let _ = tx_in.send(pb::RelayResponse {
                        room_id: msg.room_id,
                        peer_id: msg.peer_id,
                        payload_json: msg.payload_json,
                        ..Default::default()
                    });
                }
            }
        });

        let out = BroadcastStream::new(rx).filter_map(|item| async move { item.ok().map(Ok) });
        Response::ok(Box::pin(out) as ServiceStream<pb::RelayResponse>)
    }
}

pub fn build_signal_router(state: SignalState) -> Router {
    let connect = Arc::new(state).register(ConnectRouter::new());
    let (connect, _health) =
        connectrpc_health::install_static(connect, ["dev.getinkling.v1.SignalService"]);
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
}
