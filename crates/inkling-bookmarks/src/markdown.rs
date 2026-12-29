use crate::model::ParsedBookmark;
use inkling_core::parse_safe_http_url;
use std::collections::HashSet;

const MAX_INITIAL_CAPACITY: usize = 65_536;

#[must_use]
fn estimate_url_count(input: &str) -> usize {
    (input.len() / 64).min(MAX_INITIAL_CAPACITY)
}

#[must_use]
fn trim_url_token(token: &str) -> &str {
    let bytes = token.as_bytes();
    let mut start = 0_usize;
    let mut end = bytes.len();
    while start < end && matches!(bytes[start], b'<' | b'>' | b'(' | b')' | b',' | b';') {
        start += 1;
    }
    while end > start && matches!(bytes[end - 1], b'<' | b'>' | b'(' | b')' | b',' | b';') {
        end -= 1;
    }
    &token[start..end]
}

fn insert_unique_url(
    raw_url: &str,
    title: Option<&str>,
    max_entries: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<ParsedBookmark>,
) {
    if out.len() >= max_entries
        || !crate::is_safe_http_scheme_candidate(raw_url)
        || seen.contains(raw_url)
    {
        return;
    }
    let Ok(url) = parse_safe_http_url(raw_url) else {
        return;
    };
    if url.as_str() != raw_url && seen.contains(url.as_str()) {
        return;
    }
    let normalized: String = url.into();
    seen.insert(normalized.clone());
    out.push(ParsedBookmark {
        url: normalized,
        title: title.filter(|t| !t.is_empty()).map(str::to_owned),
        saved_at_ms: None,
        tags: Vec::new(),
        folder: Vec::new(),
        note: None,
    });
}

fn push_bare_urls(
    segment: &str,
    max_entries: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<ParsedBookmark>,
) {
    if out.len() >= max_entries || !segment.contains("://") {
        return;
    }
    for token in segment.split_whitespace() {
        if out.len() >= max_entries {
            break;
        }
        let cleaned = trim_url_token(token);
        if crate::is_safe_http_scheme_candidate(cleaned) {
            insert_unique_url(cleaned, None, max_entries, seen, out);
        }
    }
}

/// Fast-path parser for plain-text URL lists (no Markdown `[title](url)` links)
/// using zero-copy line trimming and single-URL-per-line detection.
#[must_use]
pub fn parse_plain_text_urls(input: &str) -> Vec<ParsedBookmark> {
    parse_plain_text_urls_with_limit(input, crate::MAX_IMPORT_BYTES, crate::MAX_IMPORT_ENTRIES)
}

/// Parses plain-text URL lists while enforcing explicit byte-size and entry-count caps.
#[must_use]
pub fn parse_plain_text_urls_with_limit(
    input: &str,
    max_bytes: usize,
    max_entries: usize,
) -> Vec<ParsedBookmark> {
    if input.len() > max_bytes || max_entries == 0 {
        return Vec::new();
    }
    let estimated = estimate_url_count(input).min(max_entries);
    let mut out = Vec::with_capacity(estimated);
    let mut seen: HashSet<String> = HashSet::with_capacity(estimated);

    for line in input.lines() {
        if out.len() >= max_entries {
            break;
        }
        let trimmed = line.trim();
        if trimmed.len() < 10 {
            continue;
        }
        let has_ws = if trimmed.is_ascii() {
            trimmed.bytes().any(|b| b.is_ascii_whitespace())
        } else {
            trimmed.contains(char::is_whitespace)
        };
        if !has_ws {
            let cleaned = trim_url_token(trimmed);
            if crate::is_safe_http_scheme_candidate(cleaned) {
                insert_unique_url(cleaned, None, max_entries, &mut seen, &mut out);
                continue;
            }
        }
        push_bare_urls(trimmed, max_entries, &mut seen, &mut out);
    }
    out
}

/// Extracts `[title](https://...)` markdown links and bare HTTP(S) URLs in a single
/// linear scan per line, skipping empty links and deduplicating by normalized URL.
#[must_use]
pub fn parse_markdown_or_text(input: &str) -> Vec<ParsedBookmark> {
    parse_markdown_or_text_with_limit(input, crate::MAX_IMPORT_BYTES, crate::MAX_IMPORT_ENTRIES)
}

/// Parses Markdown or plain-text links with explicit byte-size and entry-count caps.
#[must_use]
pub fn parse_markdown_or_text_with_limit(
    input: &str,
    max_bytes: usize,
    max_entries: usize,
) -> Vec<ParsedBookmark> {
    if input.len() > max_bytes || max_entries == 0 {
        return Vec::new();
    }
    if !input.contains("](") {
        return parse_plain_text_urls_with_limit(input, max_bytes, max_entries);
    }

    let estimated = estimate_url_count(input).min(max_entries);
    let mut out = Vec::with_capacity(estimated);
    let mut seen: HashSet<String> = HashSet::with_capacity(estimated);

    for line in input.lines() {
        if out.len() >= max_entries {
            break;
        }
        if !line.contains(':') {
            continue;
        }
        let mut cursor = line;
        while let Some(open) = cursor.find('[') {
            if out.len() >= max_entries {
                break;
            }
            push_bare_urls(&cursor[..open], max_entries, &mut seen, &mut out);

            let after_open = &cursor[open + 1..];
            let Some(close) = after_open.find("](") else {
                cursor = after_open;
                break;
            };
            let title = after_open[..close].trim();
            let after_mid = &after_open[close + 2..];
            let Some(end) = after_mid.find(')') else {
                cursor = after_open;
                break;
            };
            let raw_url = after_mid[..end].trim();
            insert_unique_url(raw_url, Some(title), max_entries, &mut seen, &mut out);
            if title.contains("://") {
                push_bare_urls(title, max_entries, &mut seen, &mut out);
            }
            cursor = &after_mid[end + 1..];
        }
        push_bare_urls(cursor, max_entries, &mut seen, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_empty_and_duplicate_links_across_markdown_and_bare_urls() {
        let input = "\
- [Empty]()
- [Blank](   )
- [First](https://example.com)
- [Exact Duplicate](https://example.com/)
- [Duplicate Markdown](https://EXAMPLE.COM/)
- https://example.com
- https://example.org/docs
- https://example.org/docs
";
        let links = parse_markdown_or_text(input);
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].url, "https://example.com/");
        assert_eq!(links[0].title.as_deref(), Some("First"));
        assert_eq!(links[1].url, "https://example.org/docs");
    }

    #[test]
    fn parses_mixed_markdown_and_bare_urls_on_single_line_in_order() {
        let input = "\
# Plain heading without urls
See https://before.example/a and [Rust](https://rust-lang.org) plus [Docs](https://docs.rs) and <https://after.example/b>
[unclosed bracket https://tail.example/c
";
        let links = parse_markdown_or_text(input);
        assert_eq!(links.len(), 5);
        assert_eq!(links[0].url, "https://before.example/a");
        assert_eq!(links[0].title, None);
        assert_eq!(links[1].url, "https://rust-lang.org/");
        assert_eq!(links[1].title.as_deref(), Some("Rust"));
        assert_eq!(links[2].url, "https://docs.rs/");
        assert_eq!(links[2].title.as_deref(), Some("Docs"));
        assert_eq!(links[3].url, "https://after.example/b");
        assert_eq!(links[3].title, None);
        assert_eq!(links[4].url, "https://tail.example/c");
        assert_eq!(links[4].title, None);
    }

    #[test]
    fn fast_path_parses_plain_text_url_lists_with_zero_copy_trimming() {
        let input = "\
  https://rust-lang.org  
\t<https://docs.rs/tokio>;
not a url line
https://example.com/a, https://example.com/b
https://RUST-LANG.ORG/
";
        let links = parse_plain_text_urls(input);
        assert_eq!(links.len(), 4);
        assert_eq!(links[0].url, "https://rust-lang.org/");
        assert_eq!(links[1].url, "https://docs.rs/tokio");
        assert_eq!(links[2].url, "https://example.com/a");
        assert_eq!(links[3].url, "https://example.com/b");
    }
}
