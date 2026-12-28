//! Native `ConnectRPC` (`dev.getinkling.v1.*`, `grpc.health.v1.Health`, `grpc.reflection.v1`),
//! official `rmcp` Streamable HTTP MCP (`/mcp`), and strictly contained `/assets/{*path}` on Axum 0.8.

use crate::services::agent::AgentServiceImpl;
use crate::services::capture::CaptureServiceImpl;
use crate::services::desktop::DesktopServiceImpl;
use crate::services::library::LibraryServiceImpl;
use crate::state::AppState;
use axum::Router;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Request, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use connectrpc::Router as ConnectRouter;
use connectrpc_reflection::Reflector;
use inkling_proto::FILE_DESCRIPTOR_SET;
use inkling_proto::dev::getinkling::v1::{
    AgentServiceExt, CaptureServiceExt, DesktopServiceExt, LibraryServiceExt,
};
use std::fmt::Write as _;
use std::io::SeekFrom;
use std::sync::Arc;
use std::time::UNIX_EPOCH;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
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
const IMMUTABLE_ASSET_CACHE_CONTROL: &str = "private, max-age=31536000, immutable";
const MUTABLE_ASSET_CACHE_CONTROL: &str = "private, max-age=3600, must-revalidate";
const HEADER_CROSS_ORIGIN_RESOURCE_POLICY: HeaderName =
    HeaderName::from_static("cross-origin-resource-policy");
const HEADER_PERMISSIONS_POLICY: HeaderName = HeaderName::from_static("permissions-policy");
const PERMISSIONS_POLICY_VALUE: &str =
    "camera=(), microphone=(), geolocation=(), payment=(), usb=()";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ByteRangeResult {
    Satisfiable { start: u64, end_inclusive: u64 },
    Unsatisfiable,
    Ignore,
}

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
        state.shutdown.clone(),
    )
    .layer(RequestBodyLimitLayer::new(MAX_MCP_BODY_BYTES));

    let host_state = state.clone();
    Router::new()
        .route("/assets/{*path}", get(serve_asset))
        .with_state(state)
        .merge(mcp)
        .fallback_service(connect.into_axum_service())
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

/// Returns `true` for trusted local desktop (`tauri://localhost`, `http(s)://tauri.localhost`),
/// loopback dev (`http://127.0.0.1:*`, `http://localhost:*`), and browser-extension origins.
#[must_use]
pub fn is_allowed_cors_origin(origin: &str) -> bool {
    let trimmed = origin.trim();
    if trimmed.is_empty() || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return false;
    }
    if matches!(
        trimmed,
        "tauri://localhost" | "http://tauri.localhost" | "https://tauri.localhost"
    ) {
        return true;
    }
    if let Some(rest) = trimmed
        .strip_prefix("http://127.0.0.1")
        .or_else(|| trimmed.strip_prefix("http://localhost"))
    {
        return rest.is_empty()
            || rest
                .strip_prefix(':')
                .is_some_and(|port| !port.is_empty() && port.parse::<u16>().is_ok());
    }
    if let Some(ext_id) = trimmed
        .strip_prefix("chrome-extension://")
        .or_else(|| trimmed.strip_prefix("moz-extension://"))
    {
        return !ext_id.is_empty()
            && !ext_id.contains('/')
            && ext_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    }
    false
}

fn apply_cors_headers(headers: &mut HeaderMap, origin: &HeaderValue) {
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin.clone());
    headers.insert(header::VARY, HeaderValue::from_static("Origin"));
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static(
            "authorization, content-type, connect-protocol-version, connect-timeout-ms, x-inkling-client, x-inkling-desktop, x-user-agent",
        ),
    );
    headers.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("content-type, connect-content-encoding"),
    );
}

async fn cors_middleware(req: Request<Body>, next: Next) -> Response {
    let allowed_origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .filter(|origin| is_allowed_cors_origin(origin))
        .and_then(|origin| HeaderValue::from_str(origin).ok());

    if req.method() == axum::http::Method::OPTIONS {
        let mut resp = StatusCode::NO_CONTENT.into_response();
        if let Some(ref origin) = allowed_origin {
            apply_cors_headers(resp.headers_mut(), origin);
        }
        return resp;
    }

    let mut response = next.run(req).await;
    if let Some(ref origin) = allowed_origin {
        apply_cors_headers(response.headers_mut(), origin);
    }
    response
}

async fn security_headers_middleware(req: Request<Body>, next: Next) -> Response {
    let is_asset = req.uri().path().starts_with("/assets/");
    let mut response = next.run(req).await;
    if is_asset {
        response.headers_mut().insert(
            HEADER_CROSS_ORIGIN_RESOURCE_POLICY,
            HeaderValue::from_static("cross-origin"),
        );
    }
    apply_default_security_headers(response.headers_mut());
    response
}

fn apply_default_security_headers(headers: &mut HeaderMap) {
    headers
        .entry(header::X_CONTENT_TYPE_OPTIONS)
        .or_insert_with(|| HeaderValue::from_static("nosniff"));
    headers
        .entry(header::X_FRAME_OPTIONS)
        .or_insert_with(|| HeaderValue::from_static("DENY"));
    headers
        .entry(header::REFERRER_POLICY)
        .or_insert_with(|| HeaderValue::from_static("no-referrer"));
    headers
        .entry(HEADER_CROSS_ORIGIN_RESOURCE_POLICY)
        .or_insert_with(|| HeaderValue::from_static("same-site"));
    headers
        .entry(HEADER_PERMISSIONS_POLICY)
        .or_insert_with(|| HeaderValue::from_static(PERMISSIONS_POLICY_VALUE));
}

fn build_weak_etag(meta: &std::fs::Metadata) -> String {
    let len = meta.len();
    let (secs, nanos) = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()));
    format!("W/\"{len:x}-{secs:x}-{nanos:x}\"")
}

fn strip_weak_prefix(tag: &str) -> &str {
    tag.strip_prefix("W/").unwrap_or(tag)
}

fn etag_matches_if_none_match(header_value: &str, current_etag: &str) -> bool {
    let current_opaque = strip_weak_prefix(current_etag.trim());
    header_value.split(',').any(|candidate| {
        let trimmed = candidate.trim();
        trimmed == "*" || strip_weak_prefix(trimmed) == current_opaque
    })
}

fn is_hex_digest(segment: &str) -> bool {
    segment.len() >= 16 && segment.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_content_addressed_asset(rel_path: &str) -> bool {
    let trimmed = rel_path.trim_matches('/');
    if trimmed.starts_with("blobs/") || trimmed.starts_with("sha256/") {
        return true;
    }
    std::path::Path::new(trimmed)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(is_hex_digest)
}

fn cache_control_for_asset(rel_path: &str) -> &'static str {
    if is_content_addressed_asset(rel_path) {
        IMMUTABLE_ASSET_CACHE_CONTROL
    } else {
        MUTABLE_ASSET_CACHE_CONTROL
    }
}

fn parse_single_byte_range(header_value: &str, total_len: u64) -> ByteRangeResult {
    let trimmed = header_value.trim();
    if !trimmed
        .get(..6)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("bytes="))
    {
        return ByteRangeResult::Ignore;
    }
    let spec = trimmed[6..].trim();
    if spec.contains(',') {
        return ByteRangeResult::Ignore;
    }
    let Some((start_raw, end_raw)) = spec.split_once('-') else {
        return ByteRangeResult::Ignore;
    };
    let start_str = start_raw.trim();
    let end_str = end_raw.trim();
    if total_len == 0 {
        return ByteRangeResult::Unsatisfiable;
    }

    if start_str.is_empty() {
        let Ok(suffix) = end_str.parse::<u64>() else {
            return ByteRangeResult::Ignore;
        };
        if suffix == 0 {
            return ByteRangeResult::Unsatisfiable;
        }
        return ByteRangeResult::Satisfiable {
            start: total_len.saturating_sub(suffix),
            end_inclusive: total_len - 1,
        };
    }

    let Ok(start) = start_str.parse::<u64>() else {
        return ByteRangeResult::Ignore;
    };
    if start >= total_len {
        return ByteRangeResult::Unsatisfiable;
    }
    if end_str.is_empty() {
        return ByteRangeResult::Satisfiable {
            start,
            end_inclusive: total_len - 1,
        };
    }
    let Ok(end) = end_str.parse::<u64>() else {
        return ByteRangeResult::Ignore;
    };
    if start > end {
        return ByteRangeResult::Unsatisfiable;
    }
    ByteRangeResult::Satisfiable {
        start,
        end_inclusive: end.min(total_len - 1),
    }
}

async fn read_byte_range(
    path: &std::path::Path,
    start: u64,
    end_inclusive: u64,
) -> std::io::Result<Vec<u8>> {
    let slice_len = end_inclusive.saturating_sub(start).saturating_add(1);
    let mut file = tokio::fs::File::open(path).await?;
    file.seek(SeekFrom::Start(start)).await?;
    let mut buf = Vec::with_capacity(usize::try_from(slice_len).unwrap_or(0));
    file.take(slice_len).read_to_end(&mut buf).await?;
    Ok(buf)
}

fn apply_security_and_cache_headers(
    headers: &mut HeaderMap,
    cache_control: &'static str,
    etag: Option<HeaderValue>,
) {
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(cache_control),
    );
    if let Some(val) = etag {
        headers.insert(header::ETAG, val);
    }
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
}

fn build_asset_relative_path(rel_path: &str) -> String {
    const PREFIX: &str = "assets/";
    let mut out = String::with_capacity(PREFIX.len() + rel_path.len());
    out.push_str(PREFIX);
    out.push_str(rel_path);
    out
}

fn format_content_range(start: u64, end_inclusive: u64, total_len: u64) -> String {
    let mut out = String::with_capacity(48);
    let _ = write!(out, "bytes {start}-{end_inclusive}/{total_len}");
    out
}

fn format_unsatisfiable_content_range(total_len: u64) -> String {
    let mut out = String::with_capacity(32);
    let _ = write!(out, "bytes */{total_len}");
    out
}

/// Maximum byte length allowed for an `/assets/*` key path.
pub const MAX_ASSET_KEY_BYTES: usize = 1024;

/// Rejects malformed, path-traversing, percent-encoded traversal, drive-qualified,
/// backslash, or control-character asset keys before any filesystem lookup occurs.
pub fn validate_asset_key(rel_path: &str) -> Result<(), &'static str> {
    if rel_path.is_empty() || rel_path.len() > MAX_ASSET_KEY_BYTES {
        return Err("asset key length out of bounds");
    }
    if rel_path.starts_with('/') || rel_path.ends_with('/') {
        return Err("asset key must not have leading or trailing slash");
    }
    if rel_path
        .bytes()
        .any(|b| b < 0x20 || b == 0x7f || b == b'\\')
    {
        return Err("asset key contains control character or backslash");
    }
    let lower = rel_path.to_ascii_lowercase();
    if lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
        || lower.contains("%00")
    {
        return Err("asset key contains encoded traversal or null sequence");
    }
    for segment in rel_path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err("asset key contains invalid path segment");
        }
        if segment.as_bytes().get(1) == Some(&b':') && segment.as_bytes()[0].is_ascii_alphabetic() {
            return Err("asset key contains drive prefix");
        }
    }
    Ok(())
}

fn extract_query_token(query: Option<&str>) -> Option<&str> {
    let query = query?;
    for pair in query.split('&') {
        if let Some(val) = pair.strip_prefix("token=")
            && !val.is_empty()
        {
            return Some(val);
        }
    }
    None
}

fn authorize_asset_request(state: &AppState, headers: &HeaderMap, query: Option<&str>) -> bool {
    if !state.has_pairing_token() {
        return true;
    }
    if headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(inkling_remote::extract_bearer_token)
        .is_some_and(|token| state.verify_pairing_token(token))
    {
        return true;
    }
    extract_query_token(query).is_some_and(|token| state.verify_pairing_token(token))
}

async fn serve_asset(
    State(state): State<AppState>,
    Path(rel_path): Path<String>,
    axum::extract::RawQuery(raw_query): axum::extract::RawQuery,
    req_headers: HeaderMap,
) -> Response {
    if !authorize_asset_request(&state, &req_headers, raw_query.as_deref()) {
        let mut resp = StatusCode::UNAUTHORIZED.into_response();
        resp.headers_mut()
            .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        return resp;
    }
    if validate_asset_key(&rel_path).is_err() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let relative = build_asset_relative_path(&rel_path);
    let Ok(resolved) = state.paths.resolve_existing_asset(&relative) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(meta) = tokio::fs::metadata(&resolved).await else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let total_len = meta.len();
    let cache_control = cache_control_for_asset(&rel_path);
    let etag = build_weak_etag(&meta);
    let etag_value = HeaderValue::from_str(&etag).ok();
    if req_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|inm| etag_matches_if_none_match(inm, &etag))
    {
        let mut response = StatusCode::NOT_MODIFIED.into_response();
        apply_security_and_cache_headers(response.headers_mut(), cache_control, etag_value);
        return response;
    }

    let content_type = guess_content_type(&resolved);
    if let Some(range_header) = req_headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        match parse_single_byte_range(range_header, total_len) {
            ByteRangeResult::Unsatisfiable => {
                let mut response = StatusCode::RANGE_NOT_SATISFIABLE.into_response();
                let headers = response.headers_mut();
                headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                if let Ok(val) =
                    HeaderValue::from_str(&format_unsatisfiable_content_range(total_len))
                {
                    headers.insert(header::CONTENT_RANGE, val);
                }
                apply_security_and_cache_headers(headers, cache_control, etag_value);
                return response;
            }
            ByteRangeResult::Satisfiable {
                start,
                end_inclusive,
            } => {
                let Ok(slice) = read_byte_range(&resolved, start, end_inclusive).await else {
                    return StatusCode::NOT_FOUND.into_response();
                };
                let slice_len = slice.len();
                let mut response = (StatusCode::PARTIAL_CONTENT, slice).into_response();
                let headers = response.headers_mut();
                headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
                headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                if let Ok(val) = HeaderValue::from_str(&slice_len.to_string()) {
                    headers.insert(header::CONTENT_LENGTH, val);
                }
                if let Ok(val) =
                    HeaderValue::from_str(&format_content_range(start, end_inclusive, total_len))
                {
                    headers.insert(header::CONTENT_RANGE, val);
                }
                apply_security_and_cache_headers(headers, cache_control, etag_value);
                apply_active_asset_hardening(headers, content_type, &resolved);
                return response;
            }
            ByteRangeResult::Ignore => {}
        }
    }

    let Ok(bytes) = tokio::fs::read(&resolved).await else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let mut response = (StatusCode::OK, bytes).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    apply_security_and_cache_headers(headers, cache_control, etag_value);
    apply_active_asset_hardening(headers, content_type, &resolved);
    response
}

/// Returns `true` for active content types (HTML, XHTML, SVG, XML, JS) that could execute
/// scripts if rendered inline in a browser context.
#[must_use]
pub fn is_active_content_type(content_type: &str) -> bool {
    matches!(
        content_type,
        "text/html"
            | "application/xhtml+xml"
            | "image/svg+xml"
            | "application/xml"
            | "text/xml"
            | "application/javascript"
            | "text/javascript"
    )
}

fn sanitize_attachment_filename(path: &std::path::Path) -> String {
    const MAX_LEN: usize = 120;
    let raw = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("asset.bin");
    let mut out = String::with_capacity(raw.len().min(MAX_LEN));
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
            out.push(ch);
            if out.len() == MAX_LEN {
                break;
            }
        }
    }
    if out.is_empty() || out == "." || out == ".." {
        "asset.bin".to_owned()
    } else {
        out
    }
}

fn apply_active_asset_hardening(
    headers: &mut HeaderMap,
    content_type: &str,
    resolved: &std::path::Path,
) {
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if is_active_content_type(content_type) {
        let filename = sanitize_attachment_filename(resolved);
        let disposition = format!(r#"attachment; filename="{filename}""#);
        if let Ok(val) = HeaderValue::from_str(&disposition) {
            headers.insert(header::CONTENT_DISPOSITION, val);
        }
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; sandbox"),
        );
    }
}

fn guess_content_type(path: &std::path::Path) -> &'static str {
    let Some(ext) = path.extension() else {
        return "application/octet-stream";
    };
    if ext.eq_ignore_ascii_case("png") {
        "image/png"
    } else if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") {
        "image/jpeg"
    } else if ext.eq_ignore_ascii_case("webp") {
        "image/webp"
    } else if ext.eq_ignore_ascii_case("gif") {
        "image/gif"
    } else if ext.eq_ignore_ascii_case("svg") {
        "image/svg+xml"
    } else if ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm") {
        "text/html"
    } else if ext.eq_ignore_ascii_case("xhtml") {
        "application/xhtml+xml"
    } else if ext.eq_ignore_ascii_case("xml") {
        "application/xml"
    } else if ext.eq_ignore_ascii_case("js") || ext.eq_ignore_ascii_case("mjs") {
        "application/javascript"
    } else if ext.eq_ignore_ascii_case("pdf") {
        "application/pdf"
    } else {
        "application/octet-stream"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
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
    async fn desktop_window_preflight_allows_every_header_the_desktop_transport_sends() {
        let dir = tempdir().expect("tempdir");
        let paths = LibraryPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");
        let db = LibraryDb::open_in_memory().await.expect("db");
        let app = build_router(AppState::new(db, paths));

        // What packages/inkling-rpc/src/transport.ts sets on a desktop client's calls,
        // plus what Connect itself adds. A header missing here fails every call.
        let sent = [
            "authorization",
            "content-type",
            "connect-protocol-version",
            "x-inkling-client",
        ];
        for origin in [
            "tauri://localhost",
            "http://tauri.localhost",
            "https://tauri.localhost",
        ] {
            let resp = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("OPTIONS")
                        .uri("/dev.getinkling.v1.LibraryService/ListCards")
                        .header(header::HOST, "127.0.0.1:41930")
                        .header(header::ORIGIN, origin)
                        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
                        .header(header::ACCESS_CONTROL_REQUEST_HEADERS, sent.join(","))
                        .body(Body::empty())
                        .expect("req"),
                )
                .await
                .expect("oneshot");
            assert!(resp.status().is_success(), "{origin}: {}", resp.status());
            let allowed = resp
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_HEADERS)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let allowed: Vec<&str> = allowed.split(',').map(str::trim).collect();
            for header in sent {
                assert!(
                    allowed.contains(&header),
                    "{origin} does not allow {header}"
                );
            }
        }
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
}
