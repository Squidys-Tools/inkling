//! Official `rmcp`-powered Model Context Protocol server for Inkling,
//! supporting Streamable HTTP (`/mcp`) on the Axum backend port and stdio for CLI tools.

pub mod http;
pub mod params;
pub mod tools;

pub use http::mcp_router;
pub use tools::InklingMcpServer;

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::{Request, StatusCode, header};
    use inkling_core::LibraryPaths;
    use inkling_db::LibraryDb;
    use std::sync::Arc;
    use tempfile::tempdir;
    use tokio_util::sync::CancellationToken;
    use tower::ServiceExt;

    #[tokio::test]
    async fn streamable_http_mcp_endpoint_initializes_cleanly() {
        let dir = tempdir().expect("tempdir");
        let paths = Arc::new(LibraryPaths::new(dir.path().to_path_buf()));
        paths.ensure_dirs().expect("dirs");
        let db = Arc::new(LibraryDb::open_in_memory().await.expect("db"));
        let app = mcp_router(db, paths, CancellationToken::new());

        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"test-client","version":"1.0.0"}}}"#;
        let resp = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header(header::HOST, "127.0.0.1:41930")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::ACCEPT, "application/json, text/event-stream")
                    .body(Body::from(init))
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        let status = resp.status();
        let body = to_bytes(resp.into_body(), 64 * 1024).await.expect("body");
        let text = String::from_utf8_lossy(&body);
        assert_eq!(status, StatusCode::OK, "unexpected MCP response: {text}");
        assert!(
            text.contains("protocolVersion"),
            "missing init result: {text}"
        );
    }
}
