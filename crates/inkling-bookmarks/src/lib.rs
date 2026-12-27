//! Pure-Rust bookmark and read-it-later export parsers (Netscape HTML, Pocket,
//! Raindrop, Instapaper, Readwise CSV, Markdown, and plain URL lists).

pub mod csv_import;
pub mod markdown;
pub mod model;
pub mod netscape;

pub use model::{BookmarkSource, ParsedBookmark, ParsedExport};

/// Auto-detects format and parses an external export text blob into validated HTTP(S) bookmarks.
#[must_use]
pub fn parse_export(input: &str) -> ParsedExport {
    let head: String = input.chars().take(512).collect();
    let lower = head.to_ascii_lowercase();

    if lower.contains("netscape-bookmark-file")
        || lower.contains("<dt><a ")
        || lower.contains("<a href=")
    {
        return ParsedExport {
            source: BookmarkSource::NetscapeBookmarks,
            links: netscape::parse_netscape_html(input),
        };
    }

    if let Some(first_line) = input.lines().next() {
        let header_lower = first_line.to_ascii_lowercase();
        if header_lower.contains(',')
            && (header_lower.contains("url") || header_lower.contains("href"))
        {
            let (source, links) = csv_import::parse_csv(input);
            if !links.is_empty() {
                return ParsedExport { source, links };
            }
        }
    }

    let links = markdown::parse_markdown_or_text(input);
    let source = if input.contains("](") {
        BookmarkSource::Markdown
    } else {
        BookmarkSource::PlainText
    };
    ParsedExport { source, links }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_netscape_bookmark_html_and_filters_unsafe_urls() {
        let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
        <DL><p>
          <DT><A HREF="https://rust-lang.org" ADD_DATE="1700000000" TAGS="rust,systems">Rust</A>
          <DT><A HREF="javascript:alert(1)">Bad</A>
        </DL>"#;
        let parsed = parse_export(html);
        assert_eq!(parsed.source, BookmarkSource::NetscapeBookmarks);
        assert_eq!(parsed.links.len(), 1);
        assert_eq!(parsed.links[0].title.as_deref(), Some("Rust"));
        assert_eq!(parsed.links[0].saved_at_ms, Some(1_700_000_000_000));
        assert_eq!(parsed.links[0].tags, vec!["rust", "systems"]);
    }

    #[test]
    fn parses_pocket_csv_with_quoted_fields() {
        let csv = "title,url,time_added,tags\n\"Hello, World\",https://example.com/a,1700000001,\"reading|tech\"\n";
        let parsed = parse_export(csv);
        assert_eq!(parsed.source, BookmarkSource::Pocket);
        assert_eq!(parsed.links.len(), 1);
        assert_eq!(parsed.links[0].title.as_deref(), Some("Hello, World"));
        assert_eq!(parsed.links[0].tags, vec!["reading", "tech"]);
    }

    #[test]
    fn parses_markdown_links() {
        let md = "- [Inkling](https://getinkling.dev)\n- https://example.org/docs\n";
        let parsed = parse_export(md);
        assert_eq!(parsed.source, BookmarkSource::Markdown);
        assert_eq!(parsed.links.len(), 2);
        assert_eq!(parsed.links[0].title.as_deref(), Some("Inkling"));
    }
}
