use crate::tools::InklingMcpServer;
use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderValue, Request, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use inkling_ai::Embedder;
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_protocol::constant_time_eq;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// Maximum length in bytes accepted for an MCP `Authorization` header.
pub const MAX_MCP_AUTH_HEADER_BYTES: usize = 512;

/// Verifies an optional HTTP `Authorization: Bearer <token>` header against `expected`
/// in constant time, rejecting missing, empty, oversized, or control-character tokens.
#[must_use]
pub fn verify_mcp_bearer_header(expected: &str, auth_header: Option<&str>) -> bool {
    if expected.is_empty() {
        return false;
    }
    let Some(raw) = auth_header else {
        return false;
    };
    if raw.len() > MAX_MCP_AUTH_HEADER_BYTES {
        return false;
    }
    let trimmed = raw.trim();
    let Some(prefix) = trimmed.get(..6) else {
        return false;
    };
    if !prefix.eq_ignore_ascii_case("bearer") {
        return false;
    }
    let tail = &trimmed[6..];
    if !tail.as_bytes().first().is_some_and(u8::is_ascii_whitespace) {
        return false;
    }
    let token = tail.trim();
    if token.is_empty() || token.bytes().any(|b| !b.is_ascii_graphic()) {
        return false;
    }
    constant_time_eq(expected, token)
}

async fn mcp_bearer_auth_middleware(
    State(expected): State<Arc<String>>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let header_val = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    if !verify_mcp_bearer_header(expected.as_str(), header_val) {
        let mut resp = StatusCode::UNAUTHORIZED.into_response();
        resp.headers_mut()
            .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        return resp;
    }
    next.run(req).await
}

/// Builds an Axum router serving MCP Streamable HTTP on `/mcp` using the official `rmcp` SDK.
pub fn mcp_router(
    db: Arc<LibraryDb>,
    paths: Arc<LibraryPaths>,
    embedder: Arc<dyn Embedder>,
    cancellation_token: CancellationToken,
) -> Router {
    mcp_router_with_bearer_token(db, paths, embedder, cancellation_token, None)
}

/// Builds an Axum router serving MCP Streamable HTTP on `/mcp`, enforcing constant-time
/// `Authorization: Bearer <token>` authentication when `bearer_token` is configured.
pub fn mcp_router_with_bearer_token(
    db: Arc<LibraryDb>,
    paths: Arc<LibraryPaths>,
    embedder: Arc<dyn Embedder>,
    cancellation_token: CancellationToken,
    bearer_token: Option<Arc<String>>,
) -> Router {
    let mut config = StreamableHttpServerConfig::default();
    config.cancellation_token = cancellation_token;
    let service: StreamableHttpService<InklingMcpServer, LocalSessionManager> =
        StreamableHttpService::new(
            move || {
                Ok(InklingMcpServer::new(
                    Arc::clone(&db),
                    Arc::clone(&paths),
                    Arc::clone(&embedder),
                ))
            },
            Arc::new(LocalSessionManager::default()),
            config,
        );
    let router = Router::new().route_service("/mcp", service);
    match bearer_token {
        Some(token) if !token.is_empty() => router.layer(middleware::from_fn_with_state(
            token,
            mcp_bearer_auth_middleware,
        )),
        _ => router,
    }
}
