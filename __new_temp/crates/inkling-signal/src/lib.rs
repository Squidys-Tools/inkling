//! Minimal, memory-safe Rust `Axum` WebSocket signaling relay for WebRTC remote access,
//! replacing the legacy TypeScript signaling worker.

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

const MAX_ROOMS: usize = 4_096;
const ROOM_CHANNEL_CAPACITY: usize = 64;

#[derive(Debug, Clone, Default)]
pub struct SignalState {
    rooms: Arc<Mutex<HashMap<String, broadcast::Sender<String>>>>,
}

impl SignalState {
    fn join_room(&self, room_id: &str) -> Option<broadcast::Sender<String>> {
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

    pub fn active_room_count(&self) -> usize {
        self.rooms.lock().map_or(0, |guard| {
            guard.values().filter(|tx| tx.receiver_count() > 0).count()
        })
    }
}

pub fn build_signal_router(state: SignalState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ws/{room}", get(ws_room))
        .with_state(state)
}

async fn health(State(state): State<SignalState>) -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(json!({ "ok": true, "rooms": state.active_room_count() })),
    )
}

async fn ws_room(
    State(state): State<SignalState>,
    Path(room): Path<String>,
    ws: WebSocketUpgrade,
) -> Response {
    let Some(tx) = state.join_room(&room) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    ws.on_upgrade(move |socket| relay(socket, tx))
}

async fn relay(mut socket: WebSocket, tx: broadcast::Sender<String>) {
    let mut rx = tx.subscribe();
    loop {
        tokio::select! {
            incoming = socket.recv() => {
                let Some(Ok(msg)) = incoming else { break };
                if let Message::Text(text) = msg {
                    let _ = tx.send(text.to_string());
                }
            }
            forwarded = rx.recv() => {
                let Ok(payload) = forwarded else { break };
                if socket.send(Message::Text(payload.into())).await.is_err() {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    #[tokio::test]
    async fn health_endpoint_reports_active_rooms() {
        let state = SignalState::default();
        let app = build_signal_router(state);
        let resp = app
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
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
}
