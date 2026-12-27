use crate::model::ParsedBookmark;
use inkling_core::parse_safe_http_url;

/// Extracts `[title](https://...)` markdown links and bare HTTP(S) URLs.
#[must_use]
pub fn parse_markdown_or_text(input: &str) -> Vec<ParsedBookmark> {
    let mut out = Vec::new();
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
            if let Ok(url) = parse_safe_http_url(raw_url) {
                out.push(ParsedBookmark {
                    url: url.into(),
                    title: (!title.is_empty()).then(|| title.to_owned()),
                    saved_at_ms: None,
                    tags: Vec::new(),
                    folder: Vec::new(),
                    note: None,
                });
            }
            cursor = &after_mid[end + 1..];
        }

        for token in line.split_whitespace() {
            let cleaned =
                token.trim_matches(|c: char| matches!(c, '<' | '>' | '(' | ')' | ',' | ';'));
            if (cleaned.starts_with("https://") || cleaned.starts_with("http://"))
                && !out.iter().any(|b| b.url == cleaned)
                && let Ok(url) = parse_safe_http_url(cleaned)
            {
                out.push(ParsedBookmark {
                    url: url.into(),
                    title: None,
                    saved_at_ms: None,
                    tags: Vec::new(),
                    folder: Vec::new(),
                    note: None,
                });
            }
        }
    }
    out
}
