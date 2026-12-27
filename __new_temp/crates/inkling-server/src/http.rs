//! Axum 0.8 HTTP + WebSocket router for RPC, capture receiver, and contained assets.

use crate::rpc::{ClientScope, dispatch_library};
use crate::state::AppState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use inkling_protocol::rpc::{CaptureUrlInput, CreateQuoteInput, error_codes};
use inkling_protocol::{
    CapturePayloadV1, LibraryChange, RpcError, RpcNotification, RpcRequest, RpcResponse,
    constant_time_eq, cut_attribution, cut_quote, cut_title,
};
use serde_json::{Value, json};
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::trace::TraceLayer;

const MAX_HTTP_BODY_BYTES: usize = 64 * 1024 * 1024;

/// Builds the full Axum router with tracing, body limits, and typed handlers.
pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/v1/health", get(health))
        .route("/v1/rpc", post(rpc_http))
        .route("/v1/ws", get(rpc_ws))
        .route("/v1/capture", post(capture_receiver))
        .route("/assets/{*path}", get(serve_asset))
        .layer(RequestBodyLimitLayer::new(MAX_HTTP_BODY_BYTES))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn health(State(state): State<AppState>) -> impl IntoResponse {
    match state.db.status().await {
        Ok(status) => (
            StatusCode::OK,
            Json(json!({ "ok": true, "items": status.item_count, "fts5": status.fts5_enabled })),
        ),
        Err(err) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false, "error": err.to_string() })),
        ),
    }
}

async fn rpc_http(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<RpcRequest>,
) -> impl IntoResponse {
    let scope = match authorize_bearer(&state, &headers) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let response = dispatch_library(&state, scope, request).await;
    Json(response).into_response()
}

async fn rpc_ws(
    State(state): State<AppState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let scope = match authorize_bearer(&state, &headers) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    ws.on_upgrade(move |socket| handle_ws(state, scope, socket))
}

async fn handle_ws(state: AppState, scope: ClientScope, mut socket: WebSocket) {
    let mut rx = state.changes.subscribe();
    loop {
        tokio::select! {
            incoming = socket.recv() => {
                let Some(Ok(msg)) = incoming else { break };
                if let Message::Text(text) = msg {
                    let reply = match serde_json::from_str::<RpcRequest>(&text) {
                        Ok(req) => dispatch_library(&state, scope, req).await,
                        Err(err) => RpcResponse::err(
                            inkling_protocol::RpcId::Number(0),
                            RpcError::new(error_codes::PARSE_ERROR, err.to_string(), None),
                        ),
                    };
                    if let Ok(serialized) = serde_json::to_string(&reply)
                        && socket.send(Message::Text(serialized.into())).await.is_err()
                    {
                        break;
                    }
                }
            }
            change = rx.recv() => {
                let Ok(change) = change else { break };
                let note = RpcNotification::library_change(&change);
                if let Ok(serialized) = serde_json::to_string(&note)
                    && socket.send(Message::Text(serialized.into())).await.is_err()
                {
                    break;
                }
            }
        }
    }
}

async fn capture_receiver(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<CapturePayloadV1>,
) -> Response {
    if authorize_bearer(&state, &headers).is_err() {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "unauthorized" })),
        )
            .into_response();
    }
    let allowed = state
        .capture_limiter
        .lock()
        .is_ok_and(|mut limiter| limiter.allow());
    if !allowed {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({ "error": "rate limit exceeded" })),
        )
            .into_response();
    }

    let result: Result<Value, String> = match payload {
        CapturePayloadV1::Page(page) => state
            .db
            .capture_url(CaptureUrlInput {
                source_url: page.url,
                capture_source: Some("extension".to_owned()),
                title: Some(cut_title(&page.title)),
            })
            .await
            .map(|item| {
                state.emit(LibraryChange::ItemsChanged {
                    ids: vec![item.detail.id.clone()],
                });
                json!({ "id": item.detail.id, "existing": item.existing })
            })
            .map_err(|e| e.to_string()),
        CapturePayloadV1::Quote(quote) => state
            .db
            .create_quote(CreateQuoteInput {
                body: cut_quote(&quote.selection),
                attribution: Some(cut_attribution(&quote.attribution)),
                source_url: Some(quote.url),
                metadata: None,
                sample: None,
            })
            .await
            .map(|item| {
                state.emit(LibraryChange::ItemsChanged {
                    ids: vec![item.detail.id.clone()],
                });
                json!({ "id": item.detail.id, "existing": false })
            })
            .map_err(|e| e.to_string()),
        CapturePayloadV1::Image(image) => state
            .db
            .capture_url(CaptureUrlInput {
                source_url: image.image_url,
                capture_source: Some("extension-image".to_owned()),
                title: Some(cut_title(&image.alt)),
            })
            .await
            .map(|item| {
                state.emit(LibraryChange::ItemsChanged {
                    ids: vec![item.detail.id.clone()],
                });
                json!({ "id": item.detail.id, "existing": item.existing })
            })
            .map_err(|e| e.to_string()),
    };

    match result {
        Ok(body) => (StatusCode::OK, Json(body)).into_response(),
        Err(message) => {
            (StatusCode::BAD_REQUEST, Json(json!({ "error": message }))).into_response()
        }
    }
}

async fn serve_asset(State(state): State<AppState>, Path(rel_path): Path<String>) -> Response {
    let relative = format!("assets/{rel_path}");
    let Ok(resolved) = state.paths.resolve_existing_asset(&relative) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(bytes) = tokio::fs::read(&resolved).await else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let content_type = guess_content_type(resolved.extension().and_then(|e| e.to_str()));
    let mut response = (StatusCode::OK, bytes).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    response
}

fn authorize_bearer(state: &AppState, headers: &HeaderMap) -> Result<ClientScope, Response> {
    let expected = state.current_pairing_token();
    let provided = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "));
    match provided {
        Some(tok) if constant_time_eq(tok, &expected) => {
            if headers
                .get("x-inkling-client")
                .and_then(|v| v.to_str().ok())
                == Some("desktop")
            {
                Ok(ClientScope::Desktop)
            } else {
                Ok(ClientScope::Web)
            }
        }
        _ => Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "unauthorized" })),
        )
            .into_response()),
    }
}

fn guess_content_type(ext: Option<&str>) -> &'static str {
    match ext.map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("pdf") => "application/pdf",
        _ => "application/octet-stream",
    }
}
