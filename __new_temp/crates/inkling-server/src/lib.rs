//! Axum 0.8 HTTP + WebSocket server, typed JSON-RPC 2.0 dispatcher,
//! authenticated extension capture receiver, and strictly contained asset server.

pub mod http;
pub mod rpc;
pub mod state;

pub use http::build_router;
pub use rpc::{ClientScope, dispatch_library};
pub use state::AppState;

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode, header};
    use inkling_core::LibraryPaths;
    use inkling_db::LibraryDb;
    use inkling_protocol::{RpcId, RpcRequest, RpcResponse};
    use serde_json::json;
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
    async fn rpc_enforces_web_vs_desktop_scope_and_persists_notes() {
        let (state, _dir) = test_state().await;
        let token = state.current_pairing_token();
        let app = build_router(state);

        let req_body = serde_json::to_vec(&RpcRequest::new(
            RpcId::Number(1),
            "createNote",
            json!({ "title": "Axum Note", "body": "clean rpc" }),
        ))
        .expect("encode");
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/rpc")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::from(req_body))
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
            .await
            .expect("body");
        let rpc_resp: RpcResponse = serde_json::from_slice(&bytes).expect("decode");
        assert!(rpc_resp.error.is_none());

        let forbidden_body =
            serde_json::to_vec(&RpcRequest::new(RpcId::Number(2), "webAccess", json!({})))
                .expect("encode");
        let forbidden = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/rpc")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::from(forbidden_body))
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        let bytes = axum::body::to_bytes(forbidden.into_body(), 1024 * 1024)
            .await
            .expect("body");
        let rpc_resp: RpcResponse = serde_json::from_slice(&bytes).expect("decode");
        assert_eq!(
            rpc_resp.error.expect("error").code,
            inkling_protocol::rpc::error_codes::FORBIDDEN_WEB_METHOD
        );
    }

    #[tokio::test]
    async fn asset_route_serves_contained_files_and_blocks_traversal() {
        let (state, _dir) = test_state().await;
        let item_dir = state.paths.item_assets_dir("it1").expect("dir");
        fs::create_dir_all(&item_dir).expect("mkdir");
        fs::write(item_dir.join("pic.png"), b"PNGDATA").expect("write");

        let app = build_router(state);

        let ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/assets/items/it1/pic.png")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(ok.status(), StatusCode::OK);
        assert_eq!(
            ok.headers()
                .get(header::X_CONTENT_TYPE_OPTIONS)
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );

        let bad = app
            .oneshot(
                Request::builder()
                    .uri("/assets/../../etc/passwd")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(bad.status(), StatusCode::NOT_FOUND);
    }
}
