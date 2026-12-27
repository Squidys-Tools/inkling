//! Privacy-scrubbed diagnostics ring buffer and report builder.
//! Redacts user paths, bearer tokens, URLs, and query strings so diagnostic logs
//! shared for troubleshooting never leak private library contents.

use inkling_core::now_millis;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

pub const DEFAULT_CAPACITY: usize = 512;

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
        let entry = DiagnosticEntry {
            timestamp_ms: now_millis(),
            level: level.to_ascii_uppercase(),
            component: component.to_owned(),
            message: scrub_sensitive(raw_message),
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

/// Redacts bearer tokens, URL query strings/hashes, and Unix/Windows home paths.
#[must_use]
pub fn scrub_sensitive(input: &str) -> String {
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
        if lower.starts_with("http://") || lower.starts_with("https://") {
            let stripped = token.split(['?', '#']).next().unwrap_or(token);
            words.push(format!("{stripped}[REDACTED_QUERY]"));
            continue;
        }
        if token.contains("/Users/")
            || token.contains("/home/")
            || token.contains("\\Users\\")
            || lower.contains("token=")
            || lower.contains("pair=")
        {
            words.push("[REDACTED_PATH_OR_SECRET]".to_owned());
            continue;
        }
        words.push(token.to_owned());
    }
    words.join(" ")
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
}
