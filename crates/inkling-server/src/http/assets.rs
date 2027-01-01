use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use std::fmt::Write as _;
use std::io::SeekFrom;
use std::time::UNIX_EPOCH;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ByteRangeResult {
    Satisfiable { start: u64, end_inclusive: u64 },
    Unsatisfiable,
    Ignore,
}

pub(super) const IMMUTABLE_ASSET_CACHE_CONTROL: &str = "private, max-age=31536000, immutable";
pub(super) const MUTABLE_ASSET_CACHE_CONTROL: &str = "private, max-age=3600, must-revalidate";

pub(super) fn build_weak_etag(meta: &std::fs::Metadata) -> String {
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

pub(super) fn etag_matches_if_none_match(header_value: &str, current_etag: &str) -> bool {
    let current_opaque = strip_weak_prefix(current_etag.trim());
    header_value.split(',').any(|candidate| {
        let trimmed = candidate.trim();
        trimmed == "*" || strip_weak_prefix(trimmed) == current_opaque
    })
}

fn is_hex_digest(segment: &str) -> bool {
    segment.len() >= 16 && segment.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn is_content_addressed_asset(rel_path: &str) -> bool {
    let trimmed = rel_path.trim_matches('/');
    if trimmed.starts_with("blobs/") || trimmed.starts_with("sha256/") {
        return true;
    }
    std::path::Path::new(trimmed)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(is_hex_digest)
}

pub(super) fn cache_control_for_asset(rel_path: &str) -> &'static str {
    if is_content_addressed_asset(rel_path) {
        IMMUTABLE_ASSET_CACHE_CONTROL
    } else {
        MUTABLE_ASSET_CACHE_CONTROL
    }
}

pub(super) fn parse_single_byte_range(header_value: &str, total_len: u64) -> ByteRangeResult {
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

pub(super) fn apply_security_and_cache_headers(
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

pub(super) fn build_asset_relative_path(rel_path: &str) -> String {
    const PREFIX: &str = "assets/";
    let mut out = String::with_capacity(PREFIX.len() + rel_path.len());
    out.push_str(PREFIX);
    out.push_str(rel_path);
    out
}

pub(super) fn format_content_range(start: u64, end_inclusive: u64, total_len: u64) -> String {
    let mut out = String::with_capacity(48);
    let _ = write!(out, "bytes {start}-{end_inclusive}/{total_len}");
    out
}

pub(super) fn format_unsatisfiable_content_range(total_len: u64) -> String {
    let mut out = String::with_capacity(32);
    let _ = write!(out, "bytes */{total_len}");
    out
}

/// Maximum byte length allowed for an `/assets/*` key path.
pub const MAX_ASSET_KEY_BYTES: usize = 1024;

/// Rejects malformed, path-traversing, percent-encoded traversal, drive-qualified,
/// backslash, or control-character asset keys before any filesystem lookup occurs.
pub fn validate_asset_key(rel_path: &str) -> Result<(), &'static str> {
    let bytes = rel_path.as_bytes();
    let len = bytes.len();
    if len == 0 || len > MAX_ASSET_KEY_BYTES {
        return Err("asset key length out of bounds");
    }
    if bytes[0] == b'/' || bytes[len - 1] == b'/' {
        return Err("asset key must not have leading or trailing slash");
    }

    let mut seg_start = 0_usize;
    let mut i = 0_usize;
    while i < len {
        let b = bytes[i];
        if b < 0x20 || b == 0x7f || b == b'\\' {
            return Err("asset key contains control character or backslash");
        }
        if b == b'%' && i + 2 < len {
            let h1 = bytes[i + 1];
            let h2 = bytes[i + 2].to_ascii_lowercase();
            let forbidden = (h1 == b'2' && matches!(h2, b'e' | b'f'))
                || (h1 == b'5' && h2 == b'c')
                || (h1 == b'0' && h2 == b'0');
            if forbidden {
                return Err("asset key contains encoded traversal or null sequence");
            }
        }
        if b == b'/' {
            validate_asset_segment(&bytes[seg_start..i])?;
            seg_start = i + 1;
        }
        i += 1;
    }
    validate_asset_segment(&bytes[seg_start..len])
}

#[inline]
const fn validate_asset_segment(seg: &[u8]) -> Result<(), &'static str> {
    if seg.is_empty()
        || (seg.len() == 1 && seg[0] == b'.')
        || (seg.len() == 2 && seg[0] == b'.' && seg[1] == b'.')
    {
        return Err("asset key contains invalid path segment");
    }
    if seg.len() >= 2 && seg[1] == b':' && seg[0].is_ascii_alphabetic() {
        return Err("asset key contains drive prefix");
    }
    Ok(())
}

pub(super) fn extract_query_token(query: Option<&str>) -> Option<&str> {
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

pub(super) fn authorize_asset_request(
    state: &AppState,
    headers: &HeaderMap,
    query: Option<&str>,
) -> bool {
    if !state.has_pairing_token() {
        return true;
    }
    if headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(crate::auth::extract_bearer_token)
        .is_some_and(|token| state.verify_pairing_token(token))
    {
        return true;
    }
    extract_query_token(query).is_some_and(|token| state.verify_pairing_token(token))
}

pub(super) async fn serve_asset(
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
    if let Some(range_header) = req_headers.get(header::RANGE).and_then(|v| v.to_str().ok())
        && let Some(range_resp) = serve_byte_range_response(
            &resolved,
            range_header,
            total_len,
            content_type,
            cache_control,
            etag_value.clone(),
        )
        .await
    {
        return range_resp;
    }

    let Ok(bytes) = tokio::fs::read(&resolved).await else {
        return StatusCode::NOT_FOUND.into_response();
    };

    build_asset_response(
        StatusCode::OK,
        bytes,
        content_type,
        cache_control,
        etag_value,
        &resolved,
    )
}

async fn serve_byte_range_response(
    resolved: &std::path::Path,
    range_header: &str,
    total_len: u64,
    content_type: &'static str,
    cache_control: &'static str,
    etag_value: Option<HeaderValue>,
) -> Option<Response> {
    match parse_single_byte_range(range_header, total_len) {
        ByteRangeResult::Unsatisfiable => {
            let mut response = StatusCode::RANGE_NOT_SATISFIABLE.into_response();
            let headers = response.headers_mut();
            headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
            if let Ok(val) = HeaderValue::from_str(&format_unsatisfiable_content_range(total_len)) {
                headers.insert(header::CONTENT_RANGE, val);
            }
            apply_security_and_cache_headers(headers, cache_control, etag_value);
            Some(response)
        }
        ByteRangeResult::Satisfiable {
            start,
            end_inclusive,
        } => {
            let Ok(slice) = read_byte_range(resolved, start, end_inclusive).await else {
                return Some(StatusCode::NOT_FOUND.into_response());
            };
            let slice_len = slice.len();
            let mut response = build_asset_response(
                StatusCode::PARTIAL_CONTENT,
                slice,
                content_type,
                cache_control,
                etag_value,
                resolved,
            );
            let headers = response.headers_mut();
            if let Ok(val) = HeaderValue::from_str(&slice_len.to_string()) {
                headers.insert(header::CONTENT_LENGTH, val);
            }
            if let Ok(val) =
                HeaderValue::from_str(&format_content_range(start, end_inclusive, total_len))
            {
                headers.insert(header::CONTENT_RANGE, val);
            }
            Some(response)
        }
        ByteRangeResult::Ignore => None,
    }
}

fn build_asset_response(
    status: StatusCode,
    bytes: Vec<u8>,
    content_type: &'static str,
    cache_control: &'static str,
    etag_value: Option<HeaderValue>,
    resolved: &std::path::Path,
) -> Response {
    let mut response = (status, bytes).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    apply_security_and_cache_headers(headers, cache_control, etag_value);
    apply_active_asset_hardening(headers, content_type, resolved);
    response
}

/// Returns `true` for active content types that could execute scripts if rendered inline.
///
/// Covers HTML, XHTML, SVG, XML, and JavaScript media types.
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

pub(super) fn sanitize_attachment_filename(path: &std::path::Path) -> String {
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

pub(super) fn apply_active_asset_hardening(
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

pub(super) fn guess_content_type(path: &std::path::Path) -> &'static str {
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
