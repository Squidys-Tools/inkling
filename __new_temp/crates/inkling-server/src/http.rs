//! Native `ConnectRPC` (`dev.getinkling.v1.*`, `grpc.health.v1.Health`, `grpc.reflection.v1`),
//! official `rmcp` Streamable HTTP MCP (`/mcp`), and strictly contained `/assets/{*path}` on Axum 0.8.

use crate::services::agent::AgentServiceImpl;
use crate::services::capture::CaptureServiceImpl;
use crate::services::desktop::DesktopServiceImpl;
use crate::services::library::LibraryServiceImpl;
use crate::state::AppState;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderValue, StatusCode, header};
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

const MAX_HTTP_BODY_BYTES: usize = 64 * 1024 * 1024;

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
    let (mut connect, _health_checker) = connectrpc_health::install_static(
        connect,
        [
            "dev.getinkling.v1.LibraryService",
            "dev.getinkling.v1.CaptureService",
            "dev.getinkling.v1.AgentService",
            "dev.getinkling.v1.DesktopService",
        ],
    );
    if let Ok(reflector) = Reflector::from_descriptor_set_bytes(FILE_DESCRIPTOR_SET) {
        connect = connectrpc_reflection::install(connect, reflector);
    }

    let mcp = inkling_mcp::mcp_router(
        Arc::new(state.db.clone()),
        Arc::new(state.paths.clone()),
        state.shutdown.clone(),
    );

    Router::new()
        .route("/assets/{*path}", get(serve_asset))
        .with_state(state)
        .merge(mcp)
        .fallback_service(connect.into_axum_service())
        .layer(RequestBodyLimitLayer::new(MAX_HTTP_BODY_BYTES))
        .layer(TraceLayer::new_for_http())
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
