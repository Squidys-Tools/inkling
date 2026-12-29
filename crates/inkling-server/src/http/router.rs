//! Axum router composition, Host validation (DNS rebinding protection), and per-route body limits.

use super::assets::serve_asset;
use super::cors::{cors_middleware, security_headers_middleware};
use crate::services::agent::AgentServiceImpl;
use crate::services::capture::CaptureServiceImpl;
use crate::services::desktop::DesktopServiceImpl;
use crate::services::library::LibraryServiceImpl;
use crate::state::AppState;
use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{Request, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use connectrpc::Router as ConnectRouter;
use connectrpc_reflection::Reflector;
use inkling_proto::FILE_DESCRIPTOR_SET;
use inkling_proto::dev::getinkling::v1::{
    AgentServiceExt, CaptureServiceExt, DesktopServiceExt, LibraryServiceExt,
};
use std::sync::Arc;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::trace::TraceLayer;

/// Maximum body size for upload-capable `ConnectRPC` procedures (`SaveFile`, `ImportLibrary`, etc.).
pub const MAX_HTTP_BODY_BYTES: usize = 64 * 1024 * 1024;
/// Maximum body size for standard JSON/Protobuf `ConnectRPC` endpoints (4 MiB).
pub const MAX_CONNECT_RPC_BODY_BYTES: usize = 4 * 1024 * 1024;
/// Maximum body size for browser extension `CaptureService` endpoints (2 MiB).
pub const MAX_CAPTURE_BODY_BYTES: usize = 2 * 1024 * 1024;
/// Maximum body size for Streamable HTTP MCP `/mcp` requests (1 MiB).
pub const MAX_MCP_BODY_BYTES: usize = 1024 * 1024;
const HEALTH_SERVICES: [&str; 4] = [
    "dev.getinkling.v1.LibraryService",
    "dev.getinkling.v1.CaptureService",
    "dev.getinkling.v1.AgentService",
    "dev.getinkling.v1.DesktopService",
];

/// Builds the complete Inkling backend Axum router:
/// - `ConnectRPC` services (`LibraryService`, `CaptureService`, `AgentService`, `DesktopService`)
/// - `grpc.health.v1.Health` & `grpc.reflection.v1`
/// - Official `rmcp` Streamable HTTP MCP endpoint at `/mcp`
/// - Strictly contained static asset delivery at `/assets/{*path}`
pub fn build_router(state: AppState) -> Router {
    let mut connect = ConnectRouter::new();
    connect = Arc::new(LibraryServiceImpl::new(state.clone())).register(connect);
    connect = Arc::new(CaptureServiceImpl::new(state.clone())).register(connect);
    connect = Arc::new(AgentServiceImpl::new(state.clone())).register(connect);
    connect = Arc::new(DesktopServiceImpl::new(state.clone())).register(connect);
    let (mut connect, _health_checker) =
        connectrpc_health::install_static(connect, HEALTH_SERVICES);
    if let Ok(reflector) = Reflector::from_descriptor_set_bytes(FILE_DESCRIPTOR_SET) {
        connect = connectrpc_reflection::install(connect, reflector);
    }

    let mcp = inkling_mcp::mcp_router(
        Arc::new(state.db.clone()),
        Arc::new(state.paths.clone()),
        Arc::clone(&state.embedder),
        state.shutdown.clone(),
    )
    .layer(RequestBodyLimitLayer::new(MAX_MCP_BODY_BYTES));

    let host_state = state.clone();
    Router::new()
        .route("/assets/{*path}", get(serve_asset))
        .with_state(state)
        .merge(mcp)
        .fallback_service(connect.into_axum_service())
        .layer(middleware::from_fn_with_state(
            host_state.clone(),
            refuse_stale_token_health_checks,
        ))
        .layer(middleware::from_fn(enforce_route_body_limits_middleware))
        .layer(middleware::from_fn_with_state(
            host_state,
            validate_host_middleware,
        ))
        .layer(middleware::from_fn(cors_middleware))
        .layer(middleware::from_fn(security_headers_middleware))
        .layer(RequestBodyLimitLayer::new(MAX_HTTP_BODY_BYTES))
        .layer(TraceLayer::new_for_http())
}

/// Validates an HTTP `Host` header value against loopback defaults (`localhost`, `127.0.0.1`,
/// `[::1]`) and optional configured `extra_allowed` hostnames to prevent DNS rebinding attacks.
#[must_use]
pub fn is_allowed_host(host_header: &str, extra_allowed: &[String]) -> bool {
    const LOOPBACK_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

    let trimmed = host_header.trim();
    if trimmed.is_empty()
        || trimmed
            .bytes()
            .any(|b| b <= 0x20 || b == 0x7f || matches!(b, b'/' | b'\\' | b'@' | b'?'))
    {
        return false;
    }

    let host_only = if trimmed.starts_with('[') {
        let Some(end_bracket) = trimmed.find(']') else {
            return false;
        };
        let rest = &trimmed[end_bracket + 1..];
        if !rest.is_empty() {
            let Some(port_str) = rest.strip_prefix(':') else {
                return false;
            };
            if port_str.is_empty() || port_str.parse::<u16>().is_err() {
                return false;
            }
        }
        &trimmed[..=end_bracket]
    } else if let Some((h, port_str)) = trimmed.rsplit_once(':') {
        if h.contains(':') || port_str.is_empty() || port_str.parse::<u16>().is_err() {
            return false;
        }
        h
    } else {
        trimmed
    };

    if LOOPBACK_HOSTS
        .iter()
        .any(|allowed| host_only.eq_ignore_ascii_case(allowed))
    {
        return true;
    }
    extra_allowed
        .iter()
        .any(|allowed| host_only.eq_ignore_ascii_case(allowed))
}

/// Returns the maximum permitted HTTP request body size in bytes for `path`.
#[must_use]
pub fn route_body_limit_for_path(path: &str) -> usize {
    const UPLOAD_PROCEDURES: [&str; 5] = [
        "/dev.getinkling.v1.LibraryService/SaveFile",
        "/dev.getinkling.v1.LibraryService/SaveScreenshot",
        "/dev.getinkling.v1.LibraryService/ImportLibrary",
        "/dev.getinkling.v1.LibraryService/ImportLinks",
        "/dev.getinkling.v1.AgentService/AgentSaveFile",
    ];

    if path == "/mcp" || path.starts_with("/mcp/") {
        return MAX_MCP_BODY_BYTES;
    }
    if path.starts_with("/dev.getinkling.v1.CaptureService/") {
        return MAX_CAPTURE_BODY_BYTES;
    }
    if UPLOAD_PROCEDURES.contains(&path) {
        return MAX_HTTP_BODY_BYTES;
    }
    MAX_CONNECT_RPC_BODY_BYTES
}

async fn enforce_route_body_limits_middleware(req: Request<Body>, next: Next) -> Response {
    let limit = route_body_limit_for_path(req.uri().path());
    if let Some(content_len) = req
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<usize>().ok())
        && content_len > limit
    {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }

    // For non-upload routes without a trusted Content-Length, enforce the exact byte cap
    // before forwarding to ConnectRPC/MCP handlers.
    if limit < MAX_HTTP_BODY_BYTES {
        let (parts, body) = req.into_parts();
        let Ok(bytes) = axum::body::to_bytes(body, limit).await else {
            return StatusCode::PAYLOAD_TOO_LARGE.into_response();
        };
        return next
            .run(Request::from_parts(parts, Body::from(bytes)))
            .await;
    }

    next.run(req).await
}

/// A health check that names a token is asking whether that token still works, which is how
/// the extension learns it was disconnected. One without a token stays a plain health check.
async fn refuse_stale_token_health_checks(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    if req.uri().path() == "/grpc.health.v1.Health/Check"
        && let Some(token) = req
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(crate::auth::extract_bearer_token)
        && !state.verify_pairing_token(token)
        && !state.extension.verify(token)
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    next.run(req).await
}

async fn validate_host_middleware(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    if let Some(raw_host) = req.headers().get(header::HOST) {
        let valid = raw_host
            .to_str()
            .is_ok_and(|host| is_allowed_host(host, &state.allowed_hosts));
        if !valid {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    next.run(req).await
}
