//! Privacy-scrubbed diagnostics ring buffer and report builder.
//! Redacts user paths, bearer tokens, URLs, and query strings so diagnostic logs
//! shared for troubleshooting never leak private library contents.

use inkling_core::now_millis;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

pub const DEFAULT_CAPACITY: usize = 512;
/// Maximum byte length retained for any single scrubbed diagnostic log message.
pub const MAX_MESSAGE_BYTES: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticEntry {
    pub timestamp_ms: i64,
    pub level: String,
    pub component: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct DiagnosticsBuffer {
    inner: Arc<Mutex<VecDeque<DiagnosticEntry>>>,
    capacity: usize,
}

impl Default for DiagnosticsBuffer {
    fn default() -> Self {
        Self::with_capacity(DEFAULT_CAPACITY)
    }
}

impl DiagnosticsBuffer {
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        let cap = capacity.max(16);
        Self {
            inner: Arc::new(Mutex::new(VecDeque::with_capacity(cap))),
            capacity: cap,
        }
    }

    pub fn record(&self, level: &str, component: &str, raw_message: &str) {
        let scrubbed = scrub_text(raw_message);
        let entry = DiagnosticEntry {
            timestamp_ms: now_millis(),
            level: level.to_ascii_uppercase(),
            component: component.to_owned(),
            message: truncate_message(&scrubbed, MAX_MESSAGE_BYTES),
        };
        if let Ok(mut guard) = self.inner.lock() {
            if guard.len() >= self.capacity {
                let _ = guard.pop_front();
            }
            guard.push_back(entry);
        }
    }

    /// Returns the number of entries currently stored in the O(1) ring buffer.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.lock().map_or(0, |g| g.len())
    }

    /// Returns `true` when no diagnostic entries have been recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[must_use]
    pub fn entries(&self) -> Vec<DiagnosticEntry> {
        self.inner.lock().map_or_else(
            |_| Vec::new(),
            |g| {
                let mut out = Vec::with_capacity(g.len());
                out.extend(g.iter().cloned());
                out
            },
        )
    }

    /// Formats a clean plain-text diagnostic report safe to attach to an issue.
    ///
    /// Preallocates the output `String` directly from the locked ring buffer without cloning entries.
    #[must_use]
    pub fn format_report(&self, app_version: &str) -> String {
        const HEADER_OVERHEAD: usize = 128;
        const ENTRY_OVERHEAD: usize = 32;

        let Ok(guard) = self.inner.lock() else {
            return format_report_header(app_version, HEADER_OVERHEAD);
        };
        let estimated_len: usize = HEADER_OVERHEAD
            + app_version.len()
            + guard
                .iter()
                .map(|e| ENTRY_OVERHEAD + e.level.len() + e.component.len() + e.message.len())
                .sum::<usize>();
        let mut out = format_report_header(app_version, estimated_len);
        for entry in &*guard {
            let _ = writeln!(
                out,
                "[{}] {} [{}] {}",
                entry.timestamp_ms, entry.level, entry.component, entry.message
            );
        }
        out
    }
}

fn format_report_header(app_version: &str, capacity: usize) -> String {
    let mut out = String::with_capacity(capacity);
    let _ = writeln!(out, "Inkling Diagnostics Report");
    let _ = writeln!(out, "Version: {app_version}");
    let _ = writeln!(
        out,
        "Platform: {} ({})",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let _ = writeln!(out, "---");
    out
}

#[must_use]
fn floor_utf8_boundary(input: &str, mut end: usize) -> usize {
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    end
}

/// Truncates a diagnostic message to at most `max_bytes` UTF-8 bytes on a valid char boundary.
#[must_use]
pub fn truncate_message(input: &str, max_bytes: usize) -> String {
    const SUFFIX: &str = "…";
    if input.len() <= max_bytes {
        return input.to_owned();
    }
    if max_bytes <= SUFFIX.len() {
        let end = floor_utf8_boundary(input, max_bytes);
        return input[..end].to_owned();
    }
    let end = floor_utf8_boundary(input, max_bytes - SUFFIX.len());
    format!("{}{SUFFIX}", &input[..end])
}

const API_KEY_PREFIXES: &[&str] = &[
    "sk-", "sk_live_", "sk_test_", "pk_live_", "pk_test_", "ghp_", "gho_", "ghu_", "ghs_", "ghr_",
    "glpat-", "xoxb-", "xoxp-", "AIza", "AKIA", "ASIA",
];

#[must_use]
fn trim_token_punctuation(raw: &str) -> &str {
    raw.trim_matches(|c: char| {
        matches!(
            c,
            '.' | ',' | ';' | ':' | '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>'
        )
    })
}

#[must_use]
fn is_base64url_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

#[must_use]
fn looks_like_jwt(raw: &str) -> bool {
    let trimmed = trim_token_punctuation(raw);
    if trimmed.len() < 20 || !trimmed.starts_with("eyJ") {
        return false;
    }
    let mut parts = trimmed.split('.');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(header), Some(payload), Some(sig), None) => {
            is_base64url_segment(header)
                && is_base64url_segment(payload)
                && is_base64url_segment(sig)
        }
        _ => false,
    }
}

#[must_use]
fn looks_like_api_key(raw: &str) -> bool {
    let trimmed = trim_token_punctuation(raw);
    if trimmed.len() < 16 || trimmed.contains('/') || trimmed.contains('\\') {
        return false;
    }
    let valid_chars = trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    valid_chars
        && API_KEY_PREFIXES
            .iter()
            .any(|prefix| trimmed.starts_with(prefix))
}

fn looks_like_secret_token(raw: &str) -> bool {
    if looks_like_jwt(raw) || looks_like_api_key(raw) {
        return true;
    }
    let trimmed = trim_token_punctuation(raw);
    if trimmed.len() < 32 || trimmed.contains('/') || trimmed.contains('\\') {
        return false;
    }
    if trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return true;
    }
    let valid_token_chars = trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    let has_alpha = trimmed.bytes().any(|b| b.is_ascii_alphabetic());
    let has_digit = trimmed.bytes().any(|b| b.is_ascii_digit());
    valid_token_chars && has_alpha && has_digit
}

fn starts_with_ascii_ignore_case(haystack: &str, prefix_lower: &str) -> bool {
    haystack
        .as_bytes()
        .get(..prefix_lower.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix_lower.as_bytes()))
}

use inkling_core::text::contains_ascii_ci as contains_ascii_ignore_case;

fn contains_sensitive_path_or_param(token: &str) -> bool {
    let bytes = token.as_bytes();
    let has_slash = bytes.contains(&b'/');
    let has_backslash = bytes.contains(&b'\\');
    let has_eq = bytes.contains(&b'=');
    if !(has_slash || has_backslash || has_eq) {
        return false;
    }
    if has_slash
        && (contains_ascii_ignore_case(token, "/users/")
            || contains_ascii_ignore_case(token, "/home/"))
    {
        return true;
    }
    if has_backslash && contains_ascii_ignore_case(token, "\\users\\") {
        return true;
    }
    has_eq
        && (contains_ascii_ignore_case(token, "token=")
            || contains_ascii_ignore_case(token, "key=")
            || contains_ascii_ignore_case(token, "api_key=")
            || contains_ascii_ignore_case(token, "apikey=")
            || contains_ascii_ignore_case(token, "api-key=")
            || contains_ascii_ignore_case(token, "access_token=")
            || contains_ascii_ignore_case(token, "refresh_token=")
            || contains_ascii_ignore_case(token, "secret=")
            || contains_ascii_ignore_case(token, "password=")
            || contains_ascii_ignore_case(token, "pair=")
            || contains_ascii_ignore_case(token, "jwt="))
}

#[must_use]
fn is_url_token(token: &str) -> bool {
    starts_with_ascii_ignore_case(token, "http://")
        || starts_with_ascii_ignore_case(token, "https://")
        || starts_with_ascii_ignore_case(token, "ws://")
        || starts_with_ascii_ignore_case(token, "wss://")
        || starts_with_ascii_ignore_case(token, "ftp://")
}

fn push_scrubbed_url(token: &str, out: &mut String) {
    let stripped = token.split(['?', '#']).next().unwrap_or(token);
    if let Some(scheme_end) = stripped.find("://") {
        let after_scheme = &stripped[scheme_end + 3..];
        let authority_end = after_scheme.find('/').unwrap_or(after_scheme.len());
        let authority = &after_scheme[..authority_end];
        if let Some(at_pos) = authority.rfind('@') {
            out.push_str(&stripped[..scheme_end + 3]);
            out.push_str("[REDACTED_CREDENTIALS]@");
            out.push_str(&after_scheme[at_pos + 1..]);
        } else {
            out.push_str(stripped);
        }
    } else {
        out.push_str(stripped);
    }
    if stripped.len() < token.len() {
        out.push_str("[REDACTED_QUERY]");
    }
}

/// Redacts bearer tokens, API keys, JWTs, URL credentials/queries, and Unix/Windows home paths.
#[must_use]
pub fn scrub_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut redact_next = false;
    for token in input.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        if redact_next {
            if token.eq_ignore_ascii_case("bearer") || token.eq_ignore_ascii_case("basic") {
                out.push_str(token);
                continue;
            }
            out.push_str("[REDACTED]");
            redact_next = false;
            continue;
        }
        if token.eq_ignore_ascii_case("bearer")
            || token.eq_ignore_ascii_case("authorization:")
            || token.eq_ignore_ascii_case("x-api-key:")
            || token.eq_ignore_ascii_case("api-key:")
        {
            out.push_str(token);
            redact_next = true;
            continue;
        }
        if starts_with_ascii_ignore_case(token, "bearer:")
            || starts_with_ascii_ignore_case(token, "bearer=")
        {
            out.push_str("Bearer [REDACTED]");
            continue;
        }
        if is_url_token(token) {
            push_scrubbed_url(token, &mut out);
            continue;
        }
        if contains_sensitive_path_or_param(token)
            || looks_like_secret_token(token)
            || token
                .split_once('=')
                .is_some_and(|(_, val)| looks_like_secret_token(val))
        {
            out.push_str("[REDACTED_PATH_OR_SECRET]");
            continue;
        }
        out.push_str(token);
    }
    out
}

/// Alias for [`scrub_text`] retained for backwards compatibility.
#[must_use]
pub fn scrub_sensitive(input: &str) -> String {
    scrub_text(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubs_tokens_home_paths_and_url_queries() {
        let raw = "auth failed Bearer supersecret123 for /Users/alice/library at https://example.com/item?token=abc#pair=xyz";
        let clean = scrub_sensitive(raw);
        assert!(!clean.contains("supersecret123"));
        assert!(!clean.contains("alice"));
        assert!(!clean.contains("token=abc"));
        assert!(!clean.contains("pair=xyz"));
        assert!(clean.contains("https://example.com/item"));
    }

    #[test]
    fn scrubs_windows_user_paths_hex_api_keys_and_query_tokens() {
        let hex_key = "0123456789abcdef0123456789abcdef01234567";
        let bearer = "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789abcd";
        let raw = format!(
            r"opened C:\Users\Alice\AppData\Roaming\inkling\db.sqlite with key=sk_live_999 token=tok_abc {hex_key} {bearer} ok"
        );
        let clean = scrub_text(&raw);
        assert!(!clean.contains("Alice"));
        assert!(!clean.contains(r"C:\Users"));
        assert!(!clean.contains("sk_live_999"));
        assert!(!clean.contains("tok_abc"));
        assert!(!clean.contains(hex_key));
        assert!(!clean.contains(bearer));
        assert!(clean.starts_with("opened "));
        assert!(clean.ends_with(" ok"));
    }

    #[test]
    fn ring_buffer_caps_capacity_and_formats_report() {
        let buf = DiagnosticsBuffer::with_capacity(16);
        for i in 0..24 {
            buf.record("info", "jobs", &format!("tick {i}"));
        }
        assert_eq!(buf.entries().len(), 16);
        let report = buf.format_report("0.1.0");
        assert!(report.contains("Inkling Diagnostics Report"));
        assert!(report.contains("tick 23"));
        assert!(!report.contains("tick 0\n"));
    }

    #[test]
    fn truncates_long_messages_safely_on_utf8_char_boundaries() {
        assert_eq!(truncate_message("short", 32), "short");

        let emoji_cut = truncate_message("😀🎉🔥", 7);
        assert!(emoji_cut.len() <= 7);
        assert_eq!(emoji_cut, "😀…");

        let tiny = truncate_message("日本語", 2);
        assert_eq!(tiny.len(), 0);

        let buf = DiagnosticsBuffer::with_capacity(16);
        let long_msg = "🦀日本語 ".repeat(900);
        buf.record("warn", "sync", &long_msg);
        let entries = buf.entries();
        assert_eq!(entries.len(), 1);
        assert!(entries[0].message.len() <= MAX_MESSAGE_BYTES);
        assert!(entries[0].message.ends_with('…'));
    }

    #[test]
    fn ring_buffer_preserves_fifo_order_and_preallocates_formatted_report() {
        let buf = DiagnosticsBuffer::with_capacity(16);
        assert!(buf.is_empty());
        for i in 0..20 {
            buf.record("info", "ring", &format!("event-{i}"));
        }
        assert_eq!(buf.len(), 16);
        assert!(!buf.is_empty());

        let entries = buf.entries();
        assert_eq!(entries[0].message, "event-4");
        assert_eq!(entries[15].message, "event-19");

        let report = buf.format_report("1.2.3");
        assert!(report.contains("Version: 1.2.3"));
        assert!(report.contains("event-4"));
        assert!(report.contains("event-19"));
        assert!(!report.contains("event-3"));

        let scrubbed = scrub_text("AUTHORIZATION: topsecret BEARER=abc HTTPS://example.com/a?x=1");
        assert_eq!(
            scrubbed,
            "AUTHORIZATION: [REDACTED] Bearer [REDACTED] HTTPS://example.com/a[REDACTED_QUERY]"
        );
    }

    #[test]
    fn redacts_authorization_bearer_jwts_api_keys_and_url_credentials() {
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJhbGljZSJ9.abcDEFghiJKLmnoPQR";
        let api_key = "sk-proj-secretKeyValue1234";
        let gh_token = "ghp_abcdefghij1234567890";
        let raw = format!(
            "Authorization: Bearer topSecretBearer x-api-key: rawHeaderKey jwt={jwt} {jwt} {api_key} {gh_token} https://alice:hunter2@sync.example.com/v1/items?secret=1"
        );
        let clean = scrub_text(&raw);
        assert!(!clean.contains("topSecretBearer"));
        assert!(!clean.contains("rawHeaderKey"));
        assert!(!clean.contains(jwt));
        assert!(!clean.contains(api_key));
        assert!(!clean.contains(gh_token));
        assert!(!clean.contains("alice:hunter2"));
        assert!(!clean.contains("secret=1"));
        assert!(
            clean.contains(
                "https://[REDACTED_CREDENTIALS]@sync.example.com/v1/items[REDACTED_QUERY]"
            )
        );
    }
}
