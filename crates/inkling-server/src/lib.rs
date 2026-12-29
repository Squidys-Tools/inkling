//! Native `ConnectRPC` (`dev.getinkling.v1.*`, `grpc.health.v1.Health`,
//! `grpc.reflection.v1`) and strictly contained asset server on Axum 0.8.

mod auth;
pub mod earlier;
pub mod http;
pub mod services;
pub mod state;

pub use earlier::bring_over_earlier_libraries;
pub use http::build_router;
pub use state::AppState;

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use inkling_core::LibraryPaths;
    use inkling_db::LibraryDb;
    use serde_json::{Value, json};
    use std::fs;
    use tempfile::tempdir;
    use tower::ServiceExt;

    async fn test_state() -> (AppState, tempfile::TempDir) {
        let dir = tempdir().expect("tempdir");
        let paths = LibraryPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");
        let db = LibraryDb::open_in_memory().await.expect("db");
        (AppState::new(db, paths), dir)
    }

    #[tokio::test]
    async fn connectrpc_library_capture_and_health_services_work_end_to_end() {
        let (state, _dir) = test_state().await;
        let token = state.current_pairing_token();
        let app = build_router(state);

        // 1. Standard grpc.health.v1.Health/Check over Connect JSON.
        let health = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/grpc.health.v1.Health/Check")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"service":"dev.getinkling.v1.LibraryService"}"#,
                    ))
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(health.status(), StatusCode::OK);

        // 2. Native `ConnectRPC` CreateNote.
        let create = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/dev.getinkling.v1.LibraryService/CreateNote")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::from(
                        serde_json::to_vec(&json!({
                            "title": "`ConnectRPC` Note",
                            "body": "Native protobuf!"
                        }))
                        .expect("json"),
                    ))
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(create.status(), StatusCode::OK);
        let body = axum::body::to_bytes(create.into_body(), 1024 * 1024)
            .await
            .expect("body");
        let parsed: Value = serde_json::from_slice(&body).expect("json");
        assert_eq!(parsed["item"]["title"], "`ConnectRPC` Note");

        // 3. Desktop-only `ConnectRPC` GetWebAccess denied for web client.
        let denied = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/dev.getinkling.v1.LibraryService/GetWebAccess")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::from("{}"))
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);

        // 4. Native `ConnectRPC` CaptureService/CaptureQuote.
        let quote = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/dev.getinkling.v1.CaptureService/CaptureQuote")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::from(
                        serde_json::to_vec(&json!({
                            "url": "https://example.com",
                            "selection": "Stay curious",
                            "attribution": "Example"
                        }))
                        .expect("json"),
                    ))
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(quote.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn asset_route_serves_contained_files_and_blocks_traversal() {
        let (state, _dir) = test_state().await;
        let item_dir = state.paths.item_assets_dir("it1").expect("dir");
        fs::create_dir_all(&item_dir).expect("mkdir");
        fs::write(item_dir.join("pic.png"), b"PNGDATA").expect("write");

        let token = state.current_pairing_token();
        let app = build_router(state);

        let ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/assets/items/it1/pic.png")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(ok.status(), StatusCode::OK);

        let bad = app
            .oneshot(
                Request::builder()
                    .uri("/assets/../../etc/passwd")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn unified_router_serves_official_mcp_endpoint_and_desktop_service() {
        let (state, _dir) = test_state().await;
        let app = build_router(state);

        // Official rmcp Streamable HTTP endpoint at /mcp.
        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}"#;
        let mcp = app
            .clone()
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
        assert_eq!(mcp.status(), StatusCode::OK);

        // DesktopService health check via grpc.health.v1.Health.
        let health = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/grpc.health.v1.Health/Check")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"service":"dev.getinkling.v1.DesktopService"}"#,
                    ))
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(health.status(), StatusCode::OK);
    }
}
