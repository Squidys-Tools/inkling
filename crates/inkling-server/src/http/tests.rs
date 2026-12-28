use super::assets::*;
use super::cors::*;
use super::*;
use crate::state::AppState;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use std::fs;
use tempfile::tempdir;
use tower::ServiceExt;

#[test]
fn preallocates_asset_relative_path_and_content_range_headers() {
    assert_eq!(
        build_asset_relative_path("items/it1/pic.png"),
        "assets/items/it1/pic.png"
    );
    assert_eq!(format_content_range(0, 1023, 4096), "bytes 0-1023/4096");
    assert_eq!(format_unsatisfiable_content_range(4096), "bytes */4096");
}

#[test]
fn detects_asset_content_type_case_insensitively_without_allocation() {
    assert_eq!(
        guess_content_type(std::path::Path::new("photo.PNG")),
        "image/png"
    );
    assert_eq!(
        guess_content_type(std::path::Path::new("photo.JpG")),
        "image/jpeg"
    );
    assert_eq!(
        guess_content_type(std::path::Path::new("photo.JPEG")),
        "image/jpeg"
    );
    assert_eq!(
        guess_content_type(std::path::Path::new("banner.WebP")),
        "image/webp"
    );
    assert_eq!(
        guess_content_type(std::path::Path::new("anim.GiF")),
        "image/gif"
    );
    assert_eq!(
        guess_content_type(std::path::Path::new("icon.SVG")),
        "image/svg+xml"
    );
    assert_eq!(
        guess_content_type(std::path::Path::new("paper.PDF")),
        "application/pdf"
    );
    assert_eq!(
        guess_content_type(std::path::Path::new("archive.bin")),
        "application/octet-stream"
    );
    assert_eq!(
        guess_content_type(std::path::Path::new("no_extension")),
        "application/octet-stream"
    );
}

#[test]
fn matches_weak_and_strong_if_none_match_etags() {
    let etag = r#"W/"7-65f0-123""#;
    assert!(etag_matches_if_none_match(etag, etag));
    assert!(etag_matches_if_none_match(r#""7-65f0-123""#, etag));
    assert!(etag_matches_if_none_match(
        r#""other", W/"7-65f0-123""#,
        etag
    ));
    assert!(etag_matches_if_none_match("*", etag));
    assert!(!etag_matches_if_none_match(r#"W/"8-65f0-123""#, etag));
}

#[test]
fn selects_immutable_cache_control_for_content_addressed_assets() {
    assert_eq!(
        cache_control_for_asset("items/it1/0123456789abcdef0123456789abcdef.png"),
        IMMUTABLE_ASSET_CACHE_CONTROL
    );
    assert_eq!(
        cache_control_for_asset("blobs/ab/cd/payload.webp"),
        IMMUTABLE_ASSET_CACHE_CONTROL
    );
    assert_eq!(
        cache_control_for_asset("items/it1/thumb.png"),
        MUTABLE_ASSET_CACHE_CONTROL
    );
}

#[test]
fn parses_single_byte_ranges_correctly() {
    assert_eq!(
        parse_single_byte_range("bytes=0-3", 10),
        ByteRangeResult::Satisfiable {
            start: 0,
            end_inclusive: 3,
        }
    );
    assert_eq!(
        parse_single_byte_range("bytes=6-", 10),
        ByteRangeResult::Satisfiable {
            start: 6,
            end_inclusive: 9,
        }
    );
    assert_eq!(
        parse_single_byte_range("bytes=-4", 10),
        ByteRangeResult::Satisfiable {
            start: 6,
            end_inclusive: 9,
        }
    );
    assert_eq!(
        parse_single_byte_range("bytes=2-999", 10),
        ByteRangeResult::Satisfiable {
            start: 2,
            end_inclusive: 9,
        }
    );
    assert_eq!(
        parse_single_byte_range("bytes=10-12", 10),
        ByteRangeResult::Unsatisfiable
    );
    assert_eq!(
        parse_single_byte_range("bytes=5-2", 10),
        ByteRangeResult::Unsatisfiable
    );
    assert_eq!(
        parse_single_byte_range("bytes=-0", 10),
        ByteRangeResult::Unsatisfiable
    );
    assert_eq!(
        parse_single_byte_range("bytes=0-1, 3-4", 10),
        ByteRangeResult::Ignore
    );
}

#[tokio::test]
async fn asset_route_returns_weak_etag_and_304_on_if_none_match() {
    let dir = tempdir().expect("tempdir");
    let paths = LibraryPaths::new(dir.path());
    paths.ensure_dirs().expect("dirs");
    let item_dir = paths.item_assets_dir("it-etag").expect("dir");
    fs::create_dir_all(&item_dir).expect("mkdir");
    fs::write(item_dir.join("pic.png"), b"PNGDATA").expect("write");

    let db = LibraryDb::open_in_memory().await.expect("db");
    let state = AppState::new(db, paths);
    let token = state.current_pairing_token();
    let app = build_router(state);

    let first = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/assets/items/it-etag/pic.png")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(
        first
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some(MUTABLE_ASSET_CACHE_CONTROL)
    );
    let etag = first
        .headers()
        .get(header::ETAG)
        .expect("etag header")
        .to_str()
        .expect("etag str")
        .to_owned();
    assert!(etag.starts_with("W/\""));

    let cached = app
        .oneshot(
            Request::builder()
                .uri("/assets/items/it-etag/pic.png")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::IF_NONE_MATCH, &etag)
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(cached.status(), StatusCode::NOT_MODIFIED);
    let body = axum::body::to_bytes(cached.into_body(), 1024)
        .await
        .expect("body");
    assert!(body.is_empty());
}

#[tokio::test]
async fn asset_route_sets_immutable_cache_control_for_content_addressed_file() {
    let dir = tempdir().expect("tempdir");
    let paths = LibraryPaths::new(dir.path());
    paths.ensure_dirs().expect("dirs");
    let item_dir = paths.item_assets_dir("it-hash").expect("dir");
    fs::create_dir_all(&item_dir).expect("mkdir");
    fs::write(
        item_dir.join("deadbeef0123456789abcdef01234567.png"),
        b"PNGDATA",
    )
    .expect("write");

    let db = LibraryDb::open_in_memory().await.expect("db");
    let state = AppState::new(db, paths);
    let token = state.current_pairing_token();
    let app = build_router(state);
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/assets/items/it-hash/deadbeef0123456789abcdef01234567.png")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some(IMMUTABLE_ASSET_CACHE_CONTROL)
    );
}

#[tokio::test]
async fn asset_route_serves_206_partial_content_and_416_on_invalid_range() {
    let dir = tempdir().expect("tempdir");
    let paths = LibraryPaths::new(dir.path());
    paths.ensure_dirs().expect("dirs");
    let item_dir = paths.item_assets_dir("it-range").expect("dir");
    fs::create_dir_all(&item_dir).expect("mkdir");
    fs::write(item_dir.join("doc.pdf"), b"0123456789").expect("write");

    let db = LibraryDb::open_in_memory().await.expect("db");
    let state = AppState::new(db, paths);
    let token = state.current_pairing_token();
    let app = build_router(state);

    let partial = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/assets/items/it-range/doc.pdf")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::RANGE, "bytes=2-5")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(partial.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        partial
            .headers()
            .get(header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok()),
        Some("bytes 2-5/10")
    );
    let slice = axum::body::to_bytes(partial.into_body(), 1024)
        .await
        .expect("body");
    assert_eq!(&slice[..], b"2345");

    let unsatisfiable = app
        .oneshot(
            Request::builder()
                .uri("/assets/items/it-range/doc.pdf")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::RANGE, "bytes=50-60")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(unsatisfiable.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(
        unsatisfiable
            .headers()
            .get(header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok()),
        Some("bytes */10")
    );
}

#[tokio::test]
async fn attaches_defense_in_depth_http_security_headers_to_all_responses() {
    let dir = tempdir().expect("tempdir");
    let paths = LibraryPaths::new(dir.path());
    paths.ensure_dirs().expect("dirs");
    let db = LibraryDb::open_in_memory().await.expect("db");
    let app = build_router(AppState::new(db, paths));

    let resp = app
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
    assert_eq!(resp.status(), StatusCode::OK);
    let h = resp.headers();
    assert_eq!(
        h.get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        h.get(header::X_FRAME_OPTIONS).and_then(|v| v.to_str().ok()),
        Some("DENY")
    );
    assert_eq!(
        h.get(header::REFERRER_POLICY).and_then(|v| v.to_str().ok()),
        Some("no-referrer")
    );
    assert_eq!(
        h.get("cross-origin-resource-policy")
            .and_then(|v| v.to_str().ok()),
        Some("same-site")
    );
    assert_eq!(
        h.get("permissions-policy").and_then(|v| v.to_str().ok()),
        Some(PERMISSIONS_POLICY_VALUE)
    );
}

#[test]
fn validates_host_header_against_loopback_and_configured_allowlist() {
    let empty: Vec<String> = Vec::new();
    for ok in [
        "localhost",
        "LOCALHOST:41930",
        "127.0.0.1",
        "127.0.0.1:41930",
        "[::1]",
        "[::1]:41930",
    ] {
        assert!(is_allowed_host(ok, &empty), "expected allowed host {ok}");
    }

    for bad in [
        "",
        "evil.com",
        "evil.com:41930",
        "127.0.0.1.evil.com",
        "localhost.attacker.test:41930",
        "attacker@127.0.0.1:41930",
        "127.0.0.1:notaport",
        "127.0.0.1:99999",
        "[::1",
        "[::1]extra",
        "127.0.0.1/path",
    ] {
        assert!(
            !is_allowed_host(bad, &empty),
            "expected rejected host {bad}"
        );
    }

    let extra = vec!["inkling.tailnet.ts.net".to_owned()];
    assert!(is_allowed_host("inkling.tailnet.ts.net:41930", &extra));
    assert!(!is_allowed_host("other.tailnet.ts.net:41930", &extra));
}

#[tokio::test]
async fn blocks_dns_rebinding_host_headers_with_403_and_allows_loopback() {
    let dir = tempdir().expect("tempdir");
    let paths = LibraryPaths::new(dir.path());
    paths.ensure_dirs().expect("dirs");
    let db = LibraryDb::open_in_memory().await.expect("db");
    let state = AppState::new(db, paths).with_allowed_hosts(vec!["my-mac.local".to_owned()]);
    let app = build_router(state);

    let rebind = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/grpc.health.v1.Health/Check")
                .header(header::HOST, "rebind.evil.example:41930")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"service":"dev.getinkling.v1.LibraryService"}"#,
                ))
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(rebind.status(), StatusCode::FORBIDDEN);

    let allowed = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/grpc.health.v1.Health/Check")
                .header(header::HOST, "my-mac.local:41930")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    r#"{"service":"dev.getinkling.v1.LibraryService"}"#,
                ))
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(allowed.status(), StatusCode::OK);
}

#[test]
fn computes_strict_per_route_request_body_limits() {
    assert_eq!(route_body_limit_for_path("/mcp"), MAX_MCP_BODY_BYTES);
    assert_eq!(
        route_body_limit_for_path("/dev.getinkling.v1.CaptureService/CapturePage"),
        MAX_CAPTURE_BODY_BYTES
    );
    assert_eq!(
        route_body_limit_for_path("/dev.getinkling.v1.LibraryService/CreateNote"),
        MAX_CONNECT_RPC_BODY_BYTES
    );
    assert_eq!(
        route_body_limit_for_path("/dev.getinkling.v1.LibraryService/SaveFile"),
        MAX_HTTP_BODY_BYTES
    );
}

#[tokio::test]
async fn rejects_oversized_bodies_on_mcp_capture_and_connectrpc_routes_with_413() {
    let dir = tempdir().expect("tempdir");
    let paths = LibraryPaths::new(dir.path());
    paths.ensure_dirs().expect("dirs");
    let db = LibraryDb::open_in_memory().await.expect("db");
    let state = AppState::new(db, paths);
    let token = state.current_pairing_token();
    let app = build_router(state);

    // Oversized MCP request (> 1 MiB)
    let mcp_over = vec![b'a'; MAX_MCP_BODY_BYTES + 1];
    let mcp_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header(header::HOST, "127.0.0.1:41930")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::ACCEPT, "application/json, text/event-stream")
                .body(Body::from(mcp_over))
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(mcp_resp.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // Oversized CaptureService request (> 2 MiB)
    let cap_over = vec![b'b'; MAX_CAPTURE_BODY_BYTES + 1];
    let cap_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/dev.getinkling.v1.CaptureService/CaptureNote")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::from(cap_over))
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(cap_resp.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // Oversized standard ConnectRPC request (> 4 MiB) via Content-Length fast-reject
    let rpc_resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/dev.getinkling.v1.LibraryService/CreateNote")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(
                    header::CONTENT_LENGTH,
                    (MAX_CONNECT_RPC_BODY_BYTES + 1).to_string(),
                )
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(rpc_resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn enforces_constant_time_bearer_auth_across_connectrpc_and_asset_routes() {
    let dir = tempdir().expect("tempdir");
    let paths = LibraryPaths::new(dir.path());
    paths.ensure_dirs().expect("dirs");
    let item_dir = paths.item_assets_dir("it-auth").expect("dir");
    fs::create_dir_all(&item_dir).expect("mkdir");
    fs::write(item_dir.join("pic.png"), b"PNGDATA").expect("write");

    let db = LibraryDb::open_in_memory().await.expect("db");
    let state = AppState::new(db, paths);
    let token = state.current_pairing_token();
    let app = build_router(state);

    // Missing or wrong bearer token rejected with 401 on /assets/*
    let missing_asset = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/assets/items/it-auth/pic.png")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(missing_asset.status(), StatusCode::UNAUTHORIZED);

    let wrong_asset = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/assets/items/it-auth/pic.png")
                .header(header::AUTHORIZATION, "Bearer wrong-token")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(wrong_asset.status(), StatusCode::UNAUTHORIZED);

    // Valid bearer token accepted on /assets/*
    let ok_asset = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/assets/items/it-auth/pic.png")
                .header(header::AUTHORIZATION, format!("bearer {token}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(ok_asset.status(), StatusCode::OK);

    // Missing or wrong bearer token rejected on ConnectRPC
    let unauth_rpc = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/dev.getinkling.v1.LibraryService/GetStatus")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, "Bearer invalid")
                .body(Body::from("{}"))
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(unauth_rpc.status(), StatusCode::UNAUTHORIZED);

    let ok_rpc = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/dev.getinkling.v1.LibraryService/GetStatus")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::from("{}"))
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(ok_rpc.status(), StatusCode::OK);
}

#[test]
fn rejects_path_traversing_and_control_character_asset_keys() {
    assert!(validate_asset_key("items/it1/pic.png").is_ok());
    assert!(validate_asset_key("blobs/ab/deadbeef01234567.webp").is_ok());

    for bad in [
        "",
        "/items/it1/pic.png",
        "items/it1/pic.png/",
        "items//it1/pic.png",
        "items/./it1/pic.png",
        "../../etc/passwd",
        "items/it1/../../library.sqlite",
        r"items\it1\pic.png",
        "items/it1/pic.png\0.jpg",
        "items/it1/bad\nname.png",
        "items/it1/bad\rname.png",
        "items/it1/%2e%2e/secret",
        "items/it1/%2Fsecret",
        "items/it1/%5csecret",
        "items/it1/file%00.png",
        "C:/Windows/System32/cmd.exe",
    ] {
        assert!(
            validate_asset_key(bad).is_err(),
            "expected validate_asset_key rejection for {bad:?}"
        );
    }
    let oversized = "a".repeat(MAX_ASSET_KEY_BYTES + 1);
    assert!(validate_asset_key(&oversized).is_err());
}

#[tokio::test]
async fn asset_endpoint_returns_400_for_traversing_or_encoded_keys() {
    let dir = tempdir().expect("tempdir");
    let paths = LibraryPaths::new(dir.path());
    paths.ensure_dirs().expect("dirs");
    let db = LibraryDb::open_in_memory().await.expect("db");
    let state = AppState::new(db, paths);
    let token = state.current_pairing_token();
    let app = build_router(state);

    for uri in [
        "/assets/../../etc/passwd",
        "/assets/items/it1/%2e%2e/secret.txt",
        "/assets/items//it1/pic.png",
    ] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "uri={uri}");
    }
}

#[tokio::test]
async fn sets_attachment_disposition_and_nosniff_on_html_svg_and_active_assets() {
    let dir = tempdir().expect("tempdir");
    let paths = LibraryPaths::new(dir.path());
    paths.ensure_dirs().expect("dirs");
    let item_dir = paths.item_assets_dir("it-active").expect("dir");
    fs::create_dir_all(&item_dir).expect("mkdir");
    fs::write(item_dir.join("vector.svg"), b"<svg onload=alert(1)/>").expect("write");
    fs::write(item_dir.join("page.html"), b"<script>alert(1)</script>").expect("write");
    fs::write(item_dir.join("photo.png"), b"PNGDATA").expect("write");

    let db = LibraryDb::open_in_memory().await.expect("db");
    let state = AppState::new(db, paths);
    let token = state.current_pairing_token();
    let app = build_router(state);

    for (file, expected_ct) in [("vector.svg", "image/svg+xml"), ("page.html", "text/html")] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/assets/items/it-active/{file}"))
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(resp.status(), StatusCode::OK);
        let h = resp.headers();
        assert_eq!(
            h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
            Some(expected_ct)
        );
        assert_eq!(
            h.get(header::X_CONTENT_TYPE_OPTIONS)
                .and_then(|v| v.to_str().ok()),
            Some("nosniff")
        );
        assert_eq!(
            h.get(header::CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok()),
            Some(format!(r#"attachment; filename="{file}""#).as_str())
        );
        assert_eq!(
            h.get(header::CONTENT_SECURITY_POLICY)
                .and_then(|v| v.to_str().ok()),
            Some("default-src 'none'; sandbox")
        );
    }

    // Safe raster images stay inline (no Content-Disposition attachment).
    let png = app
        .oneshot(
            Request::builder()
                .uri("/assets/items/it-active/photo.png")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("oneshot");
    assert_eq!(png.status(), StatusCode::OK);
    assert!(png.headers().get(header::CONTENT_DISPOSITION).is_none());
    assert_eq!(
        png.headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
}
