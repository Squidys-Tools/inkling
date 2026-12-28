use crate::model::ParsedBookmark;
use inkling_core::parse_safe_http_url;
use scraper::{Html, Selector};
use std::collections::HashSet;

/// Parses Netscape Bookmark File Format HTML (Chrome, Firefox, Safari, Arc, Brave, Pocket HTML).
#[must_use]
pub fn parse_netscape_html(html: &str) -> Vec<ParsedBookmark> {
    let doc = Html::parse_document(html);
    let Ok(sel) = Selector::parse("a[href]") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for el in doc.select(&sel) {
        let Some(href) = el.value().attr("href").map(str::trim) else {
            continue;
        };
        if href.is_empty() {
            continue;
        }
        let Ok(url) = parse_safe_http_url(href) else {
            continue;
        };
        let normalized: String = url.into();
        if !seen.insert(normalized.clone()) {
            continue;
        }
        let title_raw: String = el.text().collect();
        let title = clean_opt(&decode_html_entities(&title_raw));
        let saved_at_ms = el
            .value()
            .attr("add_date")
            .and_then(|v| v.trim().parse::<i64>().ok())
            .map(|secs| {
                if secs > 1_000_000_000_000 {
                    secs
                } else {
                    secs.saturating_mul(1_000)
                }
            });
        let tags = el.value().attr("tags").map_or_default(|raw| {
            raw.split(',')
                .map(|s| decode_html_entities(s.trim()))
                .filter(|s| !s.is_empty())
                .collect()
        });

        out.push(ParsedBookmark {
            url: normalized,
            title,
            saved_at_ms,
            tags,
            folder: Vec::new(),
            note: None,
        });
    }
    out
}

/// Decodes common HTML entities (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&#39;`, `&apos;`, `&#x27;`),
/// including double-encoded titles produced by legacy bookmark exporters.
#[must_use]
pub fn decode_html_entities(raw: &str) -> String {
    raw.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&#X27;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn clean_opt(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_common_html_entities_in_netscape_titles() {
        assert_eq!(
            decode_html_entities("Rust &amp; C++ &lt;Guide&gt; &quot;2026&quot; &#39;ok&#39;"),
            "Rust & C++ <Guide> \"2026\" 'ok'"
        );

        let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
        <DL><p>
          <DT><A HREF="https://example.com/a">R&amp;D &quot;Notes&quot; &lt;1&gt; &#39;draft&#39;</A>
          <DT><A HREF="https://example.com/b">Double &amp;amp; &amp;quot;Encoded&amp;quot; &amp;#39;Title&amp;#39;</A>
        </DL>"#;
        let parsed = parse_netscape_html(html);
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed[0].title.as_deref(),
            Some("R&D \"Notes\" <1> 'draft'")
        );
        assert_eq!(
            parsed[1].title.as_deref(),
            Some("Double & \"Encoded\" 'Title'")
        );
    }

    #[test]
    fn skips_empty_href_and_duplicate_netscape_bookmarks() {
        let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
        <DL><p>
          <DT><A HREF="">Empty</A>
          <DT><A HREF="   ">Whitespace</A>
          <DT><A HREF="https://example.com">Primary</A>
          <DT><A HREF="https://EXAMPLE.COM/">Duplicate Variant</A>
          <DT><A HREF="https://example.org/guide">Guide</A>
        </DL>"#;
        let parsed = parse_netscape_html(html);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].url, "https://example.com/");
        assert_eq!(parsed[0].title.as_deref(), Some("Primary"));
        assert_eq!(parsed[1].url, "https://example.org/guide");
    }
}
