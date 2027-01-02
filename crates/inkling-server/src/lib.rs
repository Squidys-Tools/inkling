//! Native `ConnectRPC` (`dev.getinkling.v1.*`, `grpc.health.v1.Health`,
//! `grpc.reflection.v1`) and strictly contained asset server on Axum 0.8.

mod auth;
pub mod deeplink;
pub mod earlier;
pub mod extension;
pub mod http;
pub mod services;
pub mod state;

pub use earlier::{bring_over_earlier_libraries, trails_to_piles};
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

    /// The extension's whole life: ask, be allowed, save, and be disconnected.
    #[tokio::test]
    async fn a_browser_extension_connects_saves_and_is_disconnected() {
        let (state, _dir) = test_state().await;
        let app = build_router(state.clone());
        let window_token = state.current_pairing_token();
        let extension = "chrome-extension://abcdefghijklmnop";

        let call =
            async |path: &str, origin: &str, token: Option<&str>, desktop: bool, body: Value| {
                let mut req = Request::builder()
                    .method("POST")
                    .uri(path)
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::ORIGIN, origin);
                if let Some(token) = token {
                    req = req.header(header::AUTHORIZATION, format!("Bearer {token}"));
                }
                if desktop {
                    req = req.header("x-inkling-client", "desktop");
                }
                let response = app
                    .clone()
                    .oneshot(req.body(Body::from(body.to_string())).expect("req"))
                    .await
                    .expect("oneshot");
                let status = response.status();
                let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
                    .await
                    .expect("body");
                (
                    status,
                    serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
                )
            };
        let request = "/dev.getinkling.v1.CaptureService/RequestPairing";
        let poll = "/dev.getinkling.v1.CaptureService/PollPairing";
        let health = "/grpc.health.v1.Health/Check";
        let capture = "/dev.getinkling.v1.CaptureService/CapturePage";

        let (status, _) = call(request, "https://evil.example", None, false, json!({})).await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        let (status, asked) = call(request, extension, None, false, json!({})).await;
        assert_eq!(status, StatusCode::OK, "{asked}");
        let id = asked["id"].as_str().expect("id").to_owned();
        let (_, waiting) = call(poll, extension, None, false, json!({ "requestId": id })).await;
        assert_eq!(waiting["status"], "pending");
        assert!(waiting["token"].is_null());

        let (status, answered) = call(
            "/dev.getinkling.v1.DesktopService/AnswerPairingRequest",
            "tauri://localhost",
            Some(&window_token),
            true,
            json!({ "id": id, "allow": true }),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{answered}");

        let (_, approved) = call(poll, extension, None, false, json!({ "requestId": id })).await;
        assert_eq!(approved["status"], "approved");
        let token = approved["token"].as_str().expect("token").to_owned();
        assert_ne!(token, window_token);

        let page = json!({ "url": "https://example.com/bread", "title": "Bread" });
        let (status, saved) = call(capture, extension, Some(&token), false, page.clone()).await;
        assert_eq!(status, StatusCode::OK, "{saved}");
        let (status, _) = call(health, extension, Some(&token), false, json!({})).await;
        assert_eq!(status, StatusCode::OK);

        // The extension saves and does nothing else, whatever it claims to be.
        for path in [
            "/dev.getinkling.v1.LibraryService/ListCards",
            "/dev.getinkling.v1.DesktopService/DisconnectBrowsers",
            "/dev.getinkling.v1.DesktopService/AnswerPairingRequest",
        ] {
            let (status, _) = call(path, extension, Some(&token), true, json!({})).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
        }

        let (status, _) = call(
            "/dev.getinkling.v1.DesktopService/DisconnectBrowsers",
            "tauri://localhost",
            Some(&window_token),
            true,
            json!({}),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let (status, _) = call(capture, extension, Some(&token), false, page).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _) = call(health, extension, Some(&token), false, json!({})).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        // A health check that names no token is still just a health check.
        let (status, _) = call(health, extension, None, false, json!({})).await;
        assert_eq!(status, StatusCode::OK);
    }
}
