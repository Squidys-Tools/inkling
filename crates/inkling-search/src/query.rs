/// Recognized color family keywords for visual color search.
pub const COLOR_FAMILIES: &[&str] = &[
    "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink", "brown", "white", "gray",
    "black",
];

/// Maximum results returned on keystroke instant search (never triggers embeddings or color scans).
pub const INSTANT_SEARCH_LIMIT: u32 = 48;
/// Maximum UTF-8 byte length accepted from an untrusted search query before truncation.
pub const MAX_FTS_QUERY_BYTES: usize = 512;
/// Maximum whitespace-separated tokens retained in a normalized FTS5 search query.
pub const MAX_FTS_QUERY_TOKENS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedQuery {
    pub raw: String,
    pub normalized: String,
    pub color_family: Option<&'static str>,
}

/// Truncates `raw` to at most `max_bytes` on a valid UTF-8 character boundary.
#[must_use]
pub fn truncate_query_bytes(raw: &str, max_bytes: usize) -> &str {
    if raw.len() <= max_bytes {
        return raw;
    }
    &raw[..raw.floor_char_boundary(max_bytes)]
}

/// Normalizes whitespace into a single preallocated buffer while enforcing
/// [`MAX_FTS_QUERY_BYTES`] and [`MAX_FTS_QUERY_TOKENS`] to prevent FTS5 parser exhaustion.
fn collapse_whitespace(trimmed: &str) -> String {
    let bounded = truncate_query_bytes(trimmed, MAX_FTS_QUERY_BYTES);
    if bounded.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(bounded.len());
    for (idx, word) in bounded
        .split_whitespace()
        .take(MAX_FTS_QUERY_TOKENS)
        .enumerate()
    {
        if idx > 0 {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

fn match_color_family(token: &str) -> Option<&'static str> {
    if token.len() < 3 || token.len() > 6 || !token.is_ascii() {
        return None;
    }
    if token.eq_ignore_ascii_case("grey") {
        return Some("gray");
    }
    COLOR_FAMILIES
        .iter()
        .copied()
        .find(|&family| token.eq_ignore_ascii_case(family))
}

/// Normalizes a user search string and detects single-word color queries.
#[must_use]
pub fn parse_query(raw: &str, instant: bool) -> ParsedQuery {
    let bounded_raw = truncate_query_bytes(raw.trim(), MAX_FTS_QUERY_BYTES);
    let trimmed = bounded_raw.trim_end_matches(['?', '.', ',', '!']).trim();
    let normalized = collapse_whitespace(trimmed);
    let color_family = if instant {
        None
    } else {
        match_color_family(&normalized)
    };
    ParsedQuery {
        raw: raw.to_owned(),
        normalized,
        color_family,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_british_grey_alias_and_strips_trailing_punctuation() {
        let grey = parse_query("grey", false);
        assert_eq!(grey.normalized, "grey");
        assert_eq!(grey.color_family, Some("gray"));

        let grey_punct = parse_query("  GREY?! ", false);
        assert_eq!(grey_punct.normalized, "GREY");
        assert_eq!(grey_punct.color_family, Some("gray"));

        let blue_punct = parse_query("blue.", false);
        assert_eq!(blue_punct.normalized, "blue");
        assert_eq!(blue_punct.color_family, Some("blue"));

        let phrase = parse_query("  rust   architecture?!  ", false);
        assert_eq!(phrase.normalized, "rust architecture");
        assert_eq!(phrase.color_family, None);

        let instant_grey = parse_query("grey!", true);
        assert_eq!(instant_grey.normalized, "grey");
        assert_eq!(instant_grey.color_family, None);

        let only_punct = parse_query("???...", false);
        assert_eq!(only_punct.normalized, "");
        assert_eq!(only_punct.color_family, None);
    }

    #[test]
    fn parses_all_color_families_case_insensitively_and_collapses_mixed_whitespace() {
        for &family in COLOR_FAMILIES {
            let upper = family.to_ascii_uppercase();
            let parsed = parse_query(&upper, false);
            assert_eq!(parsed.color_family, Some(family));
        }
        let tabbed = parse_query("  hello\t\n  world  foo  ", false);
        assert_eq!(tabbed.normalized, "hello world foo");
        assert_eq!(tabbed.color_family, None);
    }

    #[test]
    fn caps_fts5_query_byte_length_and_token_count() {
        let huge_ascii = "a".repeat(MAX_FTS_QUERY_BYTES * 4);
        let parsed_ascii = parse_query(&huge_ascii, false);
        assert!(parsed_ascii.normalized.len() <= MAX_FTS_QUERY_BYTES);

        let huge_utf8 = "🦀".repeat(MAX_FTS_QUERY_BYTES);
        let parsed_utf8 = parse_query(&huge_utf8, false);
        assert!(parsed_utf8.normalized.len() <= MAX_FTS_QUERY_BYTES);
        assert_eq!(parsed_utf8.normalized.len() % 4, 0);

        let many_tokens = (0..100)
            .map(|i| format!("w{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        let parsed_tokens = parse_query(&many_tokens, false);
        assert_eq!(
            parsed_tokens.normalized.split_whitespace().count(),
            MAX_FTS_QUERY_TOKENS
        );
    }
}
