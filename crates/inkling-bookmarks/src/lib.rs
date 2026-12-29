//! Pure-Rust bookmark and read-it-later export parsers (Netscape HTML, Pocket,
//! Raindrop, Instapaper, Readwise CSV, Markdown, and plain URL lists).

pub mod csv_import;
pub mod markdown;
pub mod model;
pub mod netscape;

pub use model::{BookmarkSource, ParsedBookmark, ParsedExport};

/// Maximum bookmark export payload size accepted for parsing (16 MiB).
pub const MAX_IMPORT_BYTES: usize = 16 * 1024 * 1024;
/// Maximum number of bookmark entries retained from a single import payload.
pub const MAX_IMPORT_ENTRIES: usize = 20_000;

/// Fast pre-filter ensuring a candidate bookmark URL starts with `http://` or `https://`
/// and contains no ASCII control characters.
#[must_use]
pub fn is_safe_http_scheme_candidate(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return false;
    }
    let bytes = trimmed.as_bytes();
    (bytes.len() > 8 && bytes[..8].eq_ignore_ascii_case(b"https://"))
        || (bytes.len() > 7 && bytes[..7].eq_ignore_ascii_case(b"http://"))
}

/// Folders every browser or app makes, which say nothing about the links in them.
fn is_root_folder(name: &str) -> bool {
    [
        "bookmarks",
        "bookmarks bar",
        "bookmarks toolbar",
        "bookmarks menu",
        "favorites bar",
        "favorites",
        "other bookmarks",
        "other favorites",
        "mobile bookmarks",
        "unsorted",
        "imported",
    ]
    .iter()
    .any(|root| name.eq_ignore_ascii_case(root))
}

#[must_use]
fn utf8_char_prefix(input: &str, max_chars: usize) -> &str {
    input
        .char_indices()
        .nth(max_chars)
        .map_or(input, |(idx, _)| &input[..idx])
}

use inkling_core::text::contains_ascii_ci as contains_ascii_ignore_case;

/// Auto-detects format and parses an external export text blob into validated HTTP(S) bookmarks.
#[must_use]
pub fn parse_export(input: &str) -> ParsedExport {
    parse_export_with_limits(input, MAX_IMPORT_BYTES, MAX_IMPORT_ENTRIES)
}

/// Parses an external bookmark export while enforcing explicit byte-size and entry-count caps.
#[must_use]
pub fn parse_export_with_limits(input: &str, max_bytes: usize, max_entries: usize) -> ParsedExport {
    if input.len() > max_bytes || max_entries == 0 {
        return ParsedExport {
            source: BookmarkSource::PlainText,
            links: Vec::new(),
        };
    }
    let head = utf8_char_prefix(input, 512);

    if contains_ascii_ignore_case(head, "netscape-bookmark-file")
        || contains_ascii_ignore_case(head, "<dt><a ")
        || contains_ascii_ignore_case(head, "<a href=")
    {
        return ParsedExport {
            source: BookmarkSource::NetscapeBookmarks,
            links: netscape::parse_netscape_html_with_limit(input, max_bytes, max_entries),
        };
    }

    if let Some(first_line) = input.lines().next()
        && first_line.contains(',')
        && (contains_ascii_ignore_case(first_line, "url")
            || contains_ascii_ignore_case(first_line, "href"))
    {
        let (source, links) = csv_import::parse_csv_with_limit(input, max_bytes, max_entries);
        if !links.is_empty() {
            return ParsedExport { source, links };
        }
    }

    if input.contains("](") {
        ParsedExport {
            source: BookmarkSource::Markdown,
            links: markdown::parse_markdown_or_text_with_limit(input, max_bytes, max_entries),
        }
    } else {
        ParsedExport {
            source: BookmarkSource::PlainText,
            links: markdown::parse_plain_text_urls_with_limit(input, max_bytes, max_entries),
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

    #[test]
    fn enforces_import_byte_cap_entry_limit_and_http_scheme_filtering() {
        let csv = concat!(
            "title,url\n",
            "JS,javascript:alert(1)\n",
            "Data,data:text/html,<script>\n",
            "File,file:///etc/passwd\n",
            "Ftp,ftp://files.example.com/a\n",
            "Ctrl,https://example.com/\tbad\n",
            "One,https://example.com/1\n",
            "Two,https://example.com/2\n",
            "Three,https://example.com/3\n",
        );
        let limited = parse_export_with_limits(csv, MAX_IMPORT_BYTES, 2);
        assert_eq!(limited.links.len(), 2);
        assert_eq!(limited.links[0].url, "https://example.com/1");
        assert_eq!(limited.links[1].url, "https://example.com/2");

        let too_large = parse_export_with_limits(csv, 16, MAX_IMPORT_ENTRIES);
        assert_eq!(too_large.links.len(), 0);

        let md = "- [Bad](javascript:alert(1))\n- [Data](data:text/html,hi)\n- [Good](https://example.com/ok)\n";
        let md_parsed = parse_export(md);
        assert_eq!(md_parsed.links.len(), 1);
        assert_eq!(md_parsed.links[0].url, "https://example.com/ok");
    }

    #[test]
    fn keeps_folders_descriptions_and_dates_from_each_format() {
        let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<H1>Bookmarks</H1>
<DL><p>
    <DT><H3 PERSONAL_TOOLBAR_FOLDER="true">Bar</H3>
    <DL><p>
        <DT><H3>Reading</H3>
        <DD>What I mean to read
        <DL><p>
            <DT><H3>Design</H3>
            <DL><p>
                <DT><A HREF="https://example.com/a">A</A>
                <DD>From a &amp; friend
            </DL><p>
            <DT><A HREF="https://example.com/b">B</A>
        </DL><p>
        <DT><A HREF="https://example.com/c">C</A>
    </DL><p>
</DL><p>"#;
        let links = parse_export(html).links;
        assert_eq!(links[0].folder, ["Reading", "Design"]);
        assert_eq!(links[0].note.as_deref(), Some("From a & friend"));
        assert_eq!(links[1].folder, ["Reading"]);
        assert_eq!(links[1].note, None);
        assert_eq!(links[2].folder, Vec::<String>::new());

        let csv = "url,folder,created,excerpt,cover\nhttps://example.com/d,Unsorted / Art,2021-03-04T05:06:07.000Z,Nice,\n";
        let link = &parse_export(csv).links[0];
        assert_eq!(link.folder, ["Art"]);
        assert_eq!(link.saved_at_ms, Some(1_614_834_367_000));
    }
}
