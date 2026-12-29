use axum::body::Body;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Request, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

pub(super) const HEADER_CROSS_ORIGIN_RESOURCE_POLICY: HeaderName =
    HeaderName::from_static("cross-origin-resource-policy");
pub(super) const HEADER_PERMISSIONS_POLICY: HeaderName =
    HeaderName::from_static("permissions-policy");
pub(super) const PERMISSIONS_POLICY_VALUE: &str =
    "camera=(), microphone=(), geolocation=(), payment=(), usb=()";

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
    is_extension_origin(trimmed)
}

/// Whether an `Origin` header names a browser extension.
pub fn is_extension_origin(origin: &str) -> bool {
    origin
        .strip_prefix("chrome-extension://")
        .or_else(|| origin.strip_prefix("moz-extension://"))
        .is_some_and(|ext_id| {
            !ext_id.is_empty()
                && ext_id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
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
            "authorization, content-type, connect-protocol-version, connect-timeout-ms, connect-accept-encoding, connect-content-encoding, x-inkling-client, x-inkling-desktop, x-user-agent",
        ),
    );
    headers.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static(
            "content-type, connect-content-encoding, connect-protocol-version",
        ),
    );
    headers.insert(
        HEADER_CROSS_ORIGIN_RESOURCE_POLICY,
        HeaderValue::from_static("cross-origin"),
    );
}

pub(super) async fn cors_middleware(req: Request<Body>, next: Next) -> Response {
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

pub(super) async fn security_headers_middleware(req: Request<Body>, next: Next) -> Response {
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

pub(super) fn apply_default_security_headers(headers: &mut HeaderMap) {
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
