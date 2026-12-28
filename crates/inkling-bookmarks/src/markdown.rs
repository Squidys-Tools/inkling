use crate::model::ParsedBookmark;
use inkling_core::parse_safe_http_url;
use std::collections::HashSet;

const MAX_INITIAL_CAPACITY: usize = 65_536;

#[must_use]
fn estimate_url_count(input: &str) -> usize {
    input
        .as_bytes()
        .windows(3)
        .filter(|window| *window == b"://")
        .count()
        .min(MAX_INITIAL_CAPACITY)
}

fn push_bare_urls(segment: &str, seen: &mut HashSet<String>, out: &mut Vec<ParsedBookmark>) {
    if !segment.contains("://") {
        return;
    }
    for token in segment.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| matches!(c, '<' | '>' | '(' | ')' | ',' | ';'));
        if cleaned.is_empty() {
            continue;
        }
        if (cleaned.starts_with("https://") || cleaned.starts_with("http://"))
            && let Ok(url) = parse_safe_http_url(cleaned)
        {
            let normalized: String = url.into();
            if seen.insert(normalized.clone()) {
                out.push(ParsedBookmark {
                    url: normalized,
                    title: None,
                    saved_at_ms: None,
                    tags: Vec::new(),
                    folder: Vec::new(),
                    note: None,
                });
            }
        }
    }
}

/// Extracts `[title](https://...)` markdown links and bare HTTP(S) URLs in a single
/// linear scan per line, skipping empty links and deduplicating by normalized URL.
#[must_use]
pub fn parse_markdown_or_text(input: &str) -> Vec<ParsedBookmark> {
    let estimated = estimate_url_count(input);
    let mut out = Vec::with_capacity(estimated);
    let mut seen: HashSet<String> = HashSet::with_capacity(estimated);

    for line in input.lines() {
        if !line.contains(':') {
            continue;
        }
        let mut cursor = line;
        while let Some(open) = cursor.find('[') {
            push_bare_urls(&cursor[..open], &mut seen, &mut out);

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
            if !raw_url.is_empty()
                && let Ok(url) = parse_safe_http_url(raw_url)
            {
                let normalized: String = url.into();
                if seen.insert(normalized.clone()) {
                    out.push(ParsedBookmark {
                        url: normalized,
                        title: (!title.is_empty()).then(|| title.to_owned()),
                        saved_at_ms: None,
                        tags: Vec::new(),
                        folder: Vec::new(),
                        note: None,
                    });
                }
            }
            if title.contains("://") {
                push_bare_urls(title, &mut seen, &mut out);
            }
            cursor = &after_mid[end + 1..];
        }
        push_bare_urls(cursor, &mut seen, &mut out);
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
}
