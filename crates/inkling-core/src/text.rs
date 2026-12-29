//! Shared zero-allocation ASCII case-insensitive search, UTF-8 boundary truncation,
//! and path prefix helpers reused across workspace crates.

/// Returns `true` if `haystack` contains `needle` using ASCII case-insensitive matching
/// without allocating lowercase copies.
#[must_use]
pub fn contains_ascii_ci(haystack: &str, needle: &str) -> bool {
    let n = needle.as_bytes();
    if n.is_empty() {
        return true;
    }
    let h = haystack.as_bytes();
    if n.len() > h.len() {
        return false;
    }
    let first_lo = n[0].to_ascii_lowercase();
    let first_hi = n[0].to_ascii_uppercase();
    let tail = &n[1..];
    let limit = h.len() - n.len() + 1;
    let mut i = 0;
    while i < limit {
        let b = h[i];
        if (b == first_lo || b == first_hi) && h[i + 1..i + n.len()].eq_ignore_ascii_case(tail) {
            return true;
        }
        i += 1;
    }
    false
}

/// Returns `true` if `path` starts with a Windows drive prefix such as `C:` or `d:`.
#[must_use]
pub const fn has_windows_drive_prefix(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Truncates `s` to at most `max_bytes` bytes without splitting a multi-byte UTF-8 codepoint.
#[must_use]
pub fn truncate_utf8_boundary(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_ci_matches_without_allocating() {
        assert!(contains_ascii_ci("Hello World", "world"));
        assert!(contains_ascii_ci("application/XHTML+xml", "xhtml"));
        assert!(!contains_ascii_ci("short", "longer-needle"));
        assert!(contains_ascii_ci("anything", ""));
    }

    #[test]
    fn detects_windows_drive_prefix() {
        assert!(has_windows_drive_prefix("C:\\foo"));
        assert!(has_windows_drive_prefix("d:/bar"));
        assert!(!has_windows_drive_prefix("/usr/bin"));
        assert!(!has_windows_drive_prefix("1:foo"));
    }

    #[test]
    fn truncates_cleanly_on_utf8_char_boundary() {
        let s = "hello 😀 world";
        assert_eq!(truncate_utf8_boundary(s, 7), "hello ");
        assert_eq!(truncate_utf8_boundary(s, 10), "hello 😀");
        assert_eq!(truncate_utf8_boundary(s, 100), s);
    }
}
