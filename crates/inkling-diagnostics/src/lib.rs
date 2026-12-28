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

    #[must_use]
    pub fn entries(&self) -> Vec<DiagnosticEntry> {
        self.inner
            .lock()
            .map_or_else(|_| Vec::new(), |g| g.iter().cloned().collect())
    }

    /// Formats a clean plain-text diagnostic report safe to copy or attach to an issue.
    #[must_use]
    pub fn format_report(&self, app_version: &str) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "Inkling Diagnostics Report");
        let _ = writeln!(out, "Version: {app_version}");
        let _ = writeln!(
            out,
            "Platform: {} ({})",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        let _ = writeln!(out, "---");
        for entry in self.entries() {
            let _ = writeln!(
                out,
                "[{}] {} [{}] {}",
                entry.timestamp_ms, entry.level, entry.component, entry.message
            );
        }
        out
    }
}

/// Truncates a diagnostic message to at most `max_bytes` UTF-8 bytes on a valid char boundary.
#[must_use]
pub fn truncate_message(input: &str, max_bytes: usize) -> String {
    const SUFFIX: &str = "…";
    if input.len() <= max_bytes {
        return input.to_owned();
    }
    if max_bytes <= SUFFIX.len() {
        let mut end = max_bytes;
        while end > 0 && !input.is_char_boundary(end) {
            end -= 1;
        }
        return input[..end].to_owned();
    }
    let mut end = max_bytes - SUFFIX.len();
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{SUFFIX}", &input[..end])
}

fn looks_like_secret_token(raw: &str) -> bool {
    let trimmed = raw.trim_matches(|c: char| {
        matches!(
            c,
            '.' | ',' | ';' | ':' | '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>'
        )
    });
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

fn contains_sensitive_path_or_param(lower: &str) -> bool {
    lower.contains("/users/")
        || lower.contains("/home/")
        || lower.contains("\\users\\")
        || lower.contains("token=")
        || lower.contains("key=")
        || lower.contains("secret=")
        || lower.contains("password=")
        || lower.contains("pair=")
}

/// Redacts bearer tokens, hex API keys, URL query strings/hashes, and Unix/Windows home paths.
#[must_use]
pub fn scrub_text(input: &str) -> String {
    let mut words = Vec::new();
    let mut redact_next = false;
    for token in input.split_whitespace() {
        if redact_next {
            words.push("[REDACTED]".to_owned());
            redact_next = false;
            continue;
        }
        let lower = token.to_ascii_lowercase();
        if lower == "bearer" || lower == "authorization:" {
            words.push(token.to_owned());
            redact_next = true;
            continue;
        }
        if lower.starts_with("bearer:") || lower.starts_with("bearer=") {
            words.push("Bearer [REDACTED]".to_owned());
            continue;
        }
        if lower.starts_with("http://") || lower.starts_with("https://") {
            let stripped = token.split(['?', '#']).next().unwrap_or(token);
            if token.contains('?') || token.contains('#') {
                words.push(format!("{stripped}[REDACTED_QUERY]"));
            } else {
                words.push(stripped.to_owned());
            }
            continue;
        }
        if contains_sensitive_path_or_param(&lower) || looks_like_secret_token(token) {
            words.push("[REDACTED_PATH_OR_SECRET]".to_owned());
            continue;
        }
        words.push(token.to_owned());
    }
    words.join(" ")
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
}
