use crate::tools::InklingMcpServer;
use axum::Router;
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// Builds an Axum router serving MCP Streamable HTTP on `/mcp` using the official `rmcp` SDK.
pub fn mcp_router(
    db: Arc<LibraryDb>,
    paths: Arc<LibraryPaths>,
    cancellation_token: CancellationToken,
) -> Router {
    let mut config = StreamableHttpServerConfig::default();
    config.cancellation_token = cancellation_token;
    let service: StreamableHttpService<InklingMcpServer, LocalSessionManager> =
        StreamableHttpService::new(
            move || Ok(InklingMcpServer::new(Arc::clone(&db), Arc::clone(&paths))),
            Arc::new(LocalSessionManager::default()),
            config,
        );
    Router::new().route_service("/mcp", service)
}
