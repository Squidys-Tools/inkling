//! Pure-Rust bookmark and read-it-later export parsers (Netscape HTML, Pocket,
//! Raindrop, Instapaper, Readwise CSV, Markdown, and plain URL lists).

pub mod csv_import;
pub mod markdown;
pub mod model;
pub mod netscape;

pub use model::{BookmarkSource, ParsedBookmark, ParsedExport};

#[must_use]
fn utf8_char_prefix(input: &str, max_chars: usize) -> &str {
    input
        .char_indices()
        .nth(max_chars)
        .map_or(input, |(idx, _)| &input[..idx])
}

#[must_use]
fn contains_ascii_ignore_case(haystack: &str, needle: &str) -> bool {
    let needle_bytes = needle.as_bytes();
    if needle_bytes.is_empty() {
        return true;
    }
    haystack
        .as_bytes()
        .windows(needle_bytes.len())
        .any(|window| window.eq_ignore_ascii_case(needle_bytes))
}

/// Auto-detects format and parses an external export text blob into validated HTTP(S) bookmarks.
#[must_use]
pub fn parse_export(input: &str) -> ParsedExport {
    let head = utf8_char_prefix(input, 512);

    if contains_ascii_ignore_case(head, "netscape-bookmark-file")
        || contains_ascii_ignore_case(head, "<dt><a ")
        || contains_ascii_ignore_case(head, "<a href=")
    {
        return ParsedExport {
            source: BookmarkSource::NetscapeBookmarks,
            links: netscape::parse_netscape_html(input),
        };
    }

    if let Some(first_line) = input.lines().next()
        && first_line.contains(',')
        && (contains_ascii_ignore_case(first_line, "url")
            || contains_ascii_ignore_case(first_line, "href"))
    {
        let (source, links) = csv_import::parse_csv(input);
        if !links.is_empty() {
            return ParsedExport { source, links };
        }
    }

    if input.contains("](") {
        ParsedExport {
            source: BookmarkSource::Markdown,
            links: markdown::parse_markdown_or_text(input),
        }
    } else {
        ParsedExport {
            source: BookmarkSource::PlainText,
            links: markdown::parse_plain_text_urls(input),
        }
    }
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

    #[test]
    fn parses_plain_text_url_list_fast_path() {
        let plain = "  https://getinkling.dev\nhttps://example.org/guide  \n";
        let parsed = parse_export(plain);
        assert_eq!(parsed.source, BookmarkSource::PlainText);
        assert_eq!(parsed.links.len(), 2);
        assert_eq!(parsed.links[0].url, "https://getinkling.dev/");
        assert_eq!(parsed.links[1].url, "https://example.org/guide");
    }
}
