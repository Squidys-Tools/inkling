use std::borrow::Cow;

/// The color families an image's pixels are sorted into.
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
}

/// Truncates `raw` to at most `max_bytes` on a valid UTF-8 character boundary.
#[must_use]
pub fn truncate_query_bytes(raw: &str, max_bytes: usize) -> &str {
    if raw.len() <= max_bytes {
        return raw;
    }
    &raw[..raw.floor_char_boundary(max_bytes)]
}

#[inline]
const fn is_stripped_fts5_char(c: char) -> bool {
    matches!(
        c,
        '"' | '*' | '^' | ':' | '(' | ')' | '{' | '}' | '+' | ';' | '\\'
    ) || c.is_control()
}

/// Sanitizes untrusted search input into a safe FTS5 query string.
///
/// Strips FTS5 column-filter prefixes (`col:term`, `{col1 col2}:term`), boolean/proximity
/// injection operators (`AND`, `OR`, `NOT`, `NEAR`, `NEAR/N`), and FTS5 metacharacters
/// (`"`, `*`, `^`, `:`, `(`, `)`, `{`, `}`, `+`) while enforcing [`MAX_FTS_QUERY_BYTES`]
/// and [`MAX_FTS_QUERY_TOKENS`].
#[must_use]
pub fn sanitize_fts5_query(raw: &str) -> String {
    let bounded = truncate_query_bytes(raw.trim(), MAX_FTS_QUERY_BYTES);
    if bounded.is_empty() {
        return String::new();
    }

    let without_braces = strip_braced_column_filters(bounded);
    let mut out = String::with_capacity(without_braces.len());
    let mut clean = String::new();
    let mut kept = 0_usize;

    for raw_token in without_braces.split_whitespace() {
        let candidate = strip_column_filter_prefix(raw_token);
        if is_fts5_boolean_operator(candidate) {
            continue;
        }
        let cleaned_slice = if candidate.chars().any(is_stripped_fts5_char) {
            clean.clear();
            for ch in candidate.chars() {
                if !is_stripped_fts5_char(ch) {
                    clean.push(ch);
                }
            }
            clean.as_str()
        } else {
            candidate
        };
        let trimmed =
            cleaned_slice.trim_matches(|c: char| matches!(c, '-' | '?' | '.' | ',' | '!'));
        if trimmed.is_empty() || !trimmed.chars().any(char::is_alphanumeric) {
            continue;
        }
        if is_fts5_boolean_operator(trimmed) {
            continue;
        }
        if kept > 0 {
            out.push(' ');
        }
        out.push_str(trimmed);
        kept += 1;
        if kept == MAX_FTS_QUERY_TOKENS {
            break;
        }
    }
    out
}

#[must_use]
fn strip_braced_column_filters(input: &str) -> Cow<'_, str> {
    if !input.as_bytes().contains(&b'{') {
        return Cow::Borrowed(input);
    }
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '{' {
            let mut depth = 1_usize;
            for inner in chars.by_ref() {
                if inner == '{' {
                    depth += 1;
                } else if inner == '}' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            if chars.peek() == Some(&':') {
                let _ = chars.next();
            }
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    Cow::Owned(out)
}

#[must_use]
fn strip_column_filter_prefix(token: &str) -> &str {
    let trimmed = token.trim_start_matches(['(', '+', '^']);
    if let Some((prefix, rest)) = trimmed.split_once(':') {
        let col = prefix.trim_start_matches('-');
        let is_column_ident =
            !col.is_empty() && col.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if is_column_ident {
            return rest;
        }
    }
    trimmed
}

#[must_use]
fn is_fts5_boolean_operator(token: &str) -> bool {
    matches!(token, "AND" | "OR" | "NOT" | "NEAR")
        || token
            .strip_prefix("NEAR/")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Normalizes a user search string.
#[must_use]
pub fn parse_query(raw: &str) -> ParsedQuery {
    // `sanitize_fts5_query` already enforces MAX_FTS_QUERY_BYTES/TOKENS and single-space joins.
    ParsedQuery {
        raw: raw.to_owned(),
        normalized: sanitize_fts5_query(raw),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_punctuation_and_mixed_whitespace() {
        assert_eq!(parse_query("  GREY?! ").normalized, "GREY");
        assert_eq!(
            parse_query("  rust   architecture?!  ").normalized,
            "rust architecture"
        );
        assert_eq!(parse_query("???...").normalized, "");
        assert_eq!(
            parse_query("  hello\t\n  world  foo  ").normalized,
            "hello world foo"
        );
    }

    #[test]
    fn caps_fts5_query_byte_length_and_token_count() {
        let huge_ascii = "a".repeat(MAX_FTS_QUERY_BYTES * 4);
        let parsed_ascii = parse_query(&huge_ascii);
        assert!(parsed_ascii.normalized.len() <= MAX_FTS_QUERY_BYTES);

        let huge_utf8 = "🦀".repeat(MAX_FTS_QUERY_BYTES);
        let parsed_utf8 = parse_query(&huge_utf8);
        assert!(parsed_utf8.normalized.len() <= MAX_FTS_QUERY_BYTES);
        assert_eq!(parsed_utf8.normalized.len() % 4, 0);

        let many_tokens = (0..100)
            .map(|i| format!("w{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        let parsed_tokens = parse_query(&many_tokens);
        assert_eq!(
            parsed_tokens.normalized.split_whitespace().count(),
            MAX_FTS_QUERY_TOKENS
        );
    }

    #[test]
    fn strips_fts5_column_filters_and_boolean_injection_operators() {
        assert_eq!(sanitize_fts5_query("title:secret"), "secret");
        assert_eq!(sanitize_fts5_query("ocr_text:password"), "password");
        assert_eq!(sanitize_fts5_query("{title body}:injected"), "injected");
        assert_eq!(
            sanitize_fts5_query("alpha OR beta NOT gamma AND delta"),
            "alpha beta gamma delta"
        );
        assert_eq!(sanitize_fts5_query("foo NEAR/5 bar"), "foo bar");
        assert_eq!(sanitize_fts5_query("foo NEAR bar"), "foo bar");
        assert_eq!(
            sanitize_fts5_query(r#""unclosed* ^boost (term)"#),
            "unclosed boost term"
        );
        assert_eq!(sanitize_fts5_query("AND OR NOT NEAR"), "");
        assert_eq!(sanitize_fts5_query("nonexistent_col:"), "");
        assert_eq!(sanitize_fts5_query("bread and butter"), "bread and butter");
    }
}
