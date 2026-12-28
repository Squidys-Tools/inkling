use crate::model::ParsedBookmark;
use inkling_core::parse_safe_http_url;
use std::collections::HashSet;

/// Extracts `[title](https://...)` markdown links and bare HTTP(S) URLs,
/// skipping empty links and deduplicating by normalized URL.
#[must_use]
pub fn parse_markdown_or_text(input: &str) -> Vec<ParsedBookmark> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for line in input.lines() {
        let mut cursor = line;
        while let Some(open) = cursor.find('[') {
            let after_open = &cursor[open + 1..];
            let Some(close) = after_open.find("](") else {
                break;
            };
            let title = after_open[..close].trim();
            let after_mid = &after_open[close + 2..];
            let Some(end) = after_mid.find(')') else {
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
            cursor = &after_mid[end + 1..];
        }

        for token in line.split_whitespace() {
            let cleaned =
                token.trim_matches(|c: char| matches!(c, '<' | '>' | '(' | ')' | ',' | ';'));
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
}
