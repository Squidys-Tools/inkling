//! HTML metadata, OpenGraph/JSON-LD, and readable article body extraction.

use crate::book::{PageBook, book_on_page};
use crate::providers::classify_url;
use crate::sanitize::{has_forbidden_uri_scheme, sanitize_article_html};
use inkling_protocol::ItemKind;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use url::Url;

/// Maximum raw HTML byte size accepted before DOM parsing (5 MiB).
pub const MAX_HTML_BYTES: usize = 5 * 1024 * 1024;
/// Maximum byte length retained for extracted document titles.
pub const MAX_TITLE_BYTES: usize = 512;
/// Maximum byte length retained for extracted document descriptions/excerpts.
pub const MAX_DESCRIPTION_BYTES: usize = 2048;

static META_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("meta").expect("valid meta selector"));
static TITLE_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("title").expect("valid title selector"));
static MAIN_SELECTORS: LazyLock<[Selector; 4]> = LazyLock::new(|| {
    [
        Selector::parse("article").expect("valid article selector"),
        Selector::parse("main").expect("valid main selector"),
        Selector::parse("[role='main']").expect("valid role=main selector"),
        Selector::parse("body").expect("valid body selector"),
    ]
});

#[must_use]
fn truncate_utf8_slice(input: &str, max_bytes: usize) -> &str {
    if input.len() <= max_bytes {
        return input;
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    input[..end].trim_end()
}

fn truncate_utf8_in_place(buf: &mut String, max_bytes: usize) {
    if buf.len() <= max_bytes {
        return;
    }
    let mut end = max_bytes;
    while end > 0 && !buf.is_char_boundary(end) {
        end -= 1;
    }
    buf.truncate(end);
    let trimmed_len = buf.trim_end().len();
    buf.truncate(trimmed_len);
}

/// Truncates `input` to at most `max_bytes` bytes without splitting a multi-byte UTF-8 character.
#[must_use]
pub fn truncate_utf8(input: &str, max_bytes: usize) -> String {
    truncate_utf8_slice(input, max_bytes).to_owned()
}

/// Returns `true` when `key` is a known analytics or ad-click tracking query parameter.
#[inline]
#[must_use]
fn is_tracking_param(key: &str) -> bool {
    let len = key.len();
    if len < 4 {
        return false;
    }
    if key.as_bytes()[..4].eq_ignore_ascii_case(b"utm_") {
        return true;
    }
    match len {
        5 => {
            key.eq_ignore_ascii_case("gclid")
                || key.eq_ignore_ascii_case("dclid")
                || key.eq_ignore_ascii_case("yclid")
                || key.eq_ignore_ascii_case("_hsmi")
        }
        6 => {
            key.eq_ignore_ascii_case("fbclid")
                || key.eq_ignore_ascii_case("gbraid")
                || key.eq_ignore_ascii_case("wbraid")
                || key.eq_ignore_ascii_case("mc_cid")
                || key.eq_ignore_ascii_case("mc_eid")
                || key.eq_ignore_ascii_case("igshid")
                || key.eq_ignore_ascii_case("_hsenc")
        }
        7 => key.eq_ignore_ascii_case("msclkid"),
        _ => false,
    }
}

fn strip_tracking_params_in_place(url: &mut Url) {
    let Some(raw_query) = url.query() else {
        return;
    };
    if raw_query.is_empty() {
        return;
    }
    let mut found_tracking = false;
    let mut needs_decode = false;
    for pair in raw_query.split('&') {
        let key = pair.split_once('=').map_or(pair, |(k, _)| k);
        if key.as_bytes().contains(&b'%') || key.as_bytes().contains(&b'+') {
            needs_decode = true;
            break;
        }
        if is_tracking_param(key) {
            found_tracking = true;
        }
    }
    if !needs_decode {
        if !found_tracking {
            return;
        }
        let mut rebuilt = String::with_capacity(raw_query.len());
        for pair in raw_query.split('&') {
            if pair.is_empty() {
                continue;
            }
            let key = pair.split_once('=').map_or(pair, |(k, _)| k);
            if is_tracking_param(key) {
                continue;
            }
            if !rebuilt.is_empty() {
                rebuilt.push('&');
            }
            rebuilt.push_str(pair);
        }
        if rebuilt.is_empty() {
            url.set_query(None);
        } else {
            url.set_query(Some(&rebuilt));
        }
        return;
    }

    if !url.query_pairs().any(|(k, _)| is_tracking_param(&k)) {
        return;
    }
    let kept: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| !is_tracking_param(k))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if kept.is_empty() {
        url.set_query(None);
    } else {
        let mut pairs = url.query_pairs_mut();
        pairs.clear();
        for (k, v) in kept {
            pairs.append_pair(&k, &v);
        }
    }
}

/// Returns a copy of `url` with common tracking query parameters (`utm_*`, `fbclid`,
/// `gclid`, etc.) removed while preserving meaningful query parameters and fragments.
#[must_use]
pub fn strip_tracking_params(url: &Url) -> Url {
    let mut cleaned = url.clone();
    strip_tracking_params_in_place(&mut cleaned);
    cleaned
}

/// Parses an HTTP(S) URL string and strips common tracking query parameters.
#[must_use]
pub fn normalize_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return None;
    }
    let bytes = trimmed.as_bytes();
    let is_http_prefix = (bytes.len() >= 8 && bytes[..8].eq_ignore_ascii_case(b"https://"))
        || (bytes.len() >= 7 && bytes[..7].eq_ignore_ascii_case(b"http://"));
    if !is_http_prefix && has_forbidden_uri_scheme(trimmed) {
        return None;
    }
    let mut parsed = Url::parse(trimmed).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return None;
    }
    strip_tracking_params_in_place(&mut parsed);
    Some(parsed.into())
}

/// Structured extraction result from an HTML document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedDocument {
    pub kind: ItemKind,
    pub title: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub published_date: Option<String>,
    pub lead_image_url: Option<String>,
    pub article_html: Option<String>,
    pub plain_text: String,
    pub reading_minutes: u32,
    /// Set when `kind` is a book.
    pub book: Option<PageBook>,
}

#[derive(Default, Clone, Copy)]
enum MetaSlot<'a> {
    #[default]
    Unseen,
    Empty,
    Value(&'a str),
}

impl<'a> MetaSlot<'a> {
    fn record(&mut self, content: Option<&'a str>) {
        if matches!(self, Self::Unseen) {
            *self = content
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map_or(Self::Empty, Self::Value);
        }
    }

    #[must_use]
    const fn value(self) -> Option<&'a str> {
        match self {
            Self::Value(val) => Some(val),
            Self::Unseen | Self::Empty => None,
        }
    }
}

#[derive(Default)]
struct MetaFields<'a> {
    og_title: MetaSlot<'a>,
    twitter_title: MetaSlot<'a>,
    og_description: MetaSlot<'a>,
    description: MetaSlot<'a>,
    author: MetaSlot<'a>,
    article_author: MetaSlot<'a>,
    published_time: MetaSlot<'a>,
    date: MetaSlot<'a>,
    og_image: MetaSlot<'a>,
    twitter_image: MetaSlot<'a>,
}

fn extract_meta_fields(doc: &Html) -> MetaFields<'_> {
    let mut fields = MetaFields::default();
    for el in doc.select(&META_SELECTOR) {
        let value = el.value();
        let content = value.attr("content");
        if let Some(prop) = value.attr("property") {
            match prop {
                "og:title" => fields.og_title.record(content),
                "og:description" => fields.og_description.record(content),
                "article:author" => fields.article_author.record(content),
                "article:published_time" => fields.published_time.record(content),
                "og:image" => fields.og_image.record(content),
                _ => {}
            }
        }
        if let Some(name) = value.attr("name") {
            match name {
                "twitter:title" => fields.twitter_title.record(content),
                "description" => fields.description.record(content),
                "author" => fields.author.record(content),
                "date" => fields.date.record(content),
                "twitter:image" => fields.twitter_image.record(content),
                _ => {}
            }
        }
    }
    fields
}

/// Extracts metadata, sanitized reader HTML, plain text, and reading time from HTML,
/// rejecting inputs larger than `MAX_HTML_BYTES` before DOM parsing.
#[must_use]
pub fn extract_document(raw_html: &str, page_url: Option<&Url>) -> ExtractedDocument {
    extract_document_with_limit(raw_html, page_url, MAX_HTML_BYTES)
}

/// Extracts document content while enforcing an explicit `max_html_bytes` cap before DOM parsing.
#[must_use]
pub fn extract_document_with_limit(
    raw_html: &str,
    page_url: Option<&Url>,
    max_html_bytes: usize,
) -> ExtractedDocument {
    let kind = page_url.map_or(ItemKind::Article, classify_url);
    if raw_html.len() > max_html_bytes {
        return ExtractedDocument {
            kind,
            title: None,
            description: None,
            author: None,
            published_date: None,
            lead_image_url: None,
            article_html: None,
            plain_text: String::new(),
            reading_minutes: 0,
            book: None,
        };
    }
    let doc = Html::parse_document(raw_html);
    let meta = extract_meta_fields(&doc);
    // A page that says it is a book is one, unless its address says it is something else.
    let book = matches!(kind, ItemKind::Article | ItemKind::Book)
        .then(|| book_on_page(&doc, page_url, kind == ItemKind::Book))
        .flatten();
    let kind = if book.is_some() { ItemKind::Book } else { kind };

    let title = meta
        .og_title
        .value()
        .or_else(|| meta.twitter_title.value())
        .map(|t| truncate_utf8_slice(t, MAX_TITLE_BYTES).to_owned())
        .or_else(|| {
            let mut fallback = first_text(&doc, &TITLE_SELECTOR)?;
            truncate_utf8_in_place(&mut fallback, MAX_TITLE_BYTES);
            Some(fallback)
        })
        .filter(|t| !t.is_empty());

    let description = meta
        .og_description
        .value()
        .or_else(|| meta.description.value())
        .map(|d| truncate_utf8(d, MAX_DESCRIPTION_BYTES))
        .filter(|d| !d.is_empty());

    let author = meta
        .author
        .value()
        .or_else(|| meta.article_author.value())
        .map(str::to_owned);

    let published_date = meta
        .published_time
        .value()
        .or_else(|| meta.date.value())
        .map(str::to_owned);

    let lead_image_url = meta
        .og_image
        .value()
        .or_else(|| meta.twitter_image.value())
        .and_then(|raw| resolve_url(page_url, raw));

    let body_fragment = pick_main_html(&doc);
    let sanitized = body_fragment
        .as_deref()
        .map(|frag| sanitize_article_html(frag, page_url))
        .filter(|s| !s.trim().is_empty());

    let plain_text = sanitized.as_deref().map_or_default(extract_plain_text);

    let word_count = plain_text.split_whitespace().count();
    let reading_minutes = if word_count == 0 {
        0
    } else {
        u32::try_from(word_count.div_ceil(220)).unwrap_or(u32::MAX)
    };

    ExtractedDocument {
        kind,
        title,
        description,
        author,
        published_date,
        lead_image_url,
        article_html: sanitized,
        plain_text,
        reading_minutes,
        book,
    }
}

fn first_text(doc: &Html, selector: &Selector) -> Option<String> {
    let el = doc.select(selector).next()?;
    let mut out = String::new();
    for chunk in el.text() {
        append_collapsed_whitespace(&mut out, chunk);
    }
    if out.is_empty() { None } else { Some(out) }
}

fn pick_main_html(doc: &Html) -> Option<String> {
    for sel in &*MAIN_SELECTORS {
        if let Some(el) = doc.select(sel).next() {
            let html = el.inner_html();
            if !html.trim().is_empty() {
                return Some(html);
            }
        }
    }
    None
}

#[must_use]
fn detect_url_scheme(input: &str) -> Option<(&str, bool)> {
    let bytes = input.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_alphabetic() {
        return None;
    }
    for (idx, &byte) in bytes.iter().enumerate().skip(1) {
        if byte == b':' {
            let has_authority = bytes.get(idx + 1..idx + 3) == Some(b"//");
            return Some((&input[..idx], has_authority));
        }
        if !(byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.')) {
            return None;
        }
    }
    None
}

fn resolve_url(base: Option<&Url>, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.bytes().any(|b| b < 0x20 || b == 0x7F)
        || has_forbidden_uri_scheme(trimmed)
    {
        return None;
    }
    let resolved = match detect_url_scheme(trimmed) {
        Some((scheme, true))
            if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") =>
        {
            Url::parse(trimmed).ok()?
        }
        Some((scheme, false))
            if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") =>
        {
            Url::parse(trimmed)
                .ok()
                .or_else(|| base.and_then(|b| b.join(trimmed).ok()))?
        }
        Some(_) => return None,
        None => base?.join(trimmed).ok()?,
    };
    if !matches!(resolved.scheme(), "http" | "https") || resolved.host_str().is_none() {
        return None;
    }
    Some(resolved.into())
}

fn extract_plain_text(html: &str) -> String {
    let fragment = Html::parse_fragment(html);
    let mut out = String::with_capacity(html.len() / 2);
    for chunk in fragment.root_element().text() {
        append_collapsed_whitespace(&mut out, chunk);
    }
    out
}

fn append_collapsed_whitespace(out: &mut String, raw: &str) {
    for word in raw.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_opengraph_metadata_article_and_reading_time() {
        let url = Url::parse("https://blog.example.com/posts/rust").expect("url");
        let html = r#"
            <html>
              <head>
                <title>Fallback</title>
                <meta property="og:title" content="Clean Rust Architecture" />
                <meta name="description" content="Zero slop rewrite." />
                <meta name="author" content="Ada" />
                <meta property="og:image" content="/cover.png" />
              </head>
              <body>
                <nav>Skip navigation</nav>
                <article>
                  <h1>Clean Rust Architecture</h1>
                  <p>Typed crates make maintenance joyful and fast.</p>
                  <script>alert('xss')</script>
                </article>
              </body>
            </html>
        "#;
        let extracted = extract_document(html, Some(&url));
        assert_eq!(extracted.kind, ItemKind::Article);
        assert_eq!(extracted.title.as_deref(), Some("Clean Rust Architecture"));
        assert_eq!(extracted.description.as_deref(), Some("Zero slop rewrite."));
        assert_eq!(extracted.author.as_deref(), Some("Ada"));
        assert_eq!(
            extracted.lead_image_url.as_deref(),
            Some("https://blog.example.com/cover.png")
        );
        assert!(
            extracted
                .plain_text
                .contains("Typed crates make maintenance joyful")
        );
        assert!(!extracted.plain_text.contains("Skip navigation"));
        assert!(
            !extracted
                .article_html
                .as_deref()
                .unwrap_or("")
                .contains("script")
        );
        assert_eq!(extracted.reading_minutes, 1);
    }

    #[test]
    fn single_pass_meta_extraction_preserves_tag_fallback_precedence() {
        let base = Url::parse("https://news.example.com/story").expect("base");
        let html = r#"
            <html>
              <head>
                <title>HTML Title</title>
                <meta name="twitter:title" content="Twitter Title" />
                <meta property="og:description" content="OG Desc" />
                <meta name="description" content="Meta Desc" />
                <meta property="article:author" content="Grace" />
                <meta name="date" content="2026-04-01" />
                <meta name="twitter:image" content="https://cdn.example.com/tw.jpg" />
              </head>
              <body><main><p>Article body text.</p></main></body>
            </html>
        "#;
        let extracted = extract_document(html, Some(&base));
        assert_eq!(extracted.title.as_deref(), Some("Twitter Title"));
        assert_eq!(extracted.description.as_deref(), Some("OG Desc"));
        assert_eq!(extracted.author.as_deref(), Some("Grace"));
        assert_eq!(extracted.published_date.as_deref(), Some("2026-04-01"));
        assert_eq!(
            extracted.lead_image_url.as_deref(),
            Some("https://cdn.example.com/tw.jpg")
        );
    }

    #[test]
    fn classifies_x_posts_videos_and_pdfs() {
        assert_eq!(
            classify_url(&Url::parse("https://x.com/rustlang/status/123").expect("url")),
            ItemKind::Post
        );
        assert_eq!(
            classify_url(&Url::parse("https://youtu.be/dQw4w9WgXcQ").expect("url")),
            ItemKind::Video
        );
        assert_eq!(
            classify_url(&Url::parse("https://arxiv.org/pdf/2501.00001.pdf").expect("url")),
            ItemKind::Pdf
        );
    }

    #[test]
    fn truncates_multibyte_utf8_titles_and_descriptions_safely() {
        let long_cjk_title = "日本語テスト🦀é".repeat(100);
        let long_emoji_desc = "🔥✨🚀 Café naïve résumé ".repeat(200);
        let html = format!(
            r#"<html><head>
                <meta property="og:title" content="{long_cjk_title}" />
                <meta name="description" content="{long_emoji_desc}" />
            </head><body><article><p>Body</p></article></body></html>"#
        );

        let extracted = extract_document(&html, None);
        let title = extracted.title.expect("title");
        let desc = extracted.description.expect("desc");
        assert!(title.len() <= MAX_TITLE_BYTES);
        assert!(desc.len() <= MAX_DESCRIPTION_BYTES);
        assert!(title.starts_with("日本語テスト🦀é"));
        assert!(desc.starts_with("🔥✨🚀"));

        assert_eq!(truncate_utf8("🦀🦀", 5), "🦀");
        assert_eq!(truncate_utf8("日本語", 4), "日");
        assert_eq!(truncate_utf8("éàü", 3), "é");
    }

    #[test]
    fn normalizes_urls_by_stripping_tracking_query_parameters() {
        assert_eq!(
            normalize_url(
                "https://example.com/post?utm_source=newsletter&id=42&fbclid=abc123&gclid=xyz&page=2#top"
            )
            .as_deref(),
            Some("https://example.com/post?id=42&page=2#top")
        );
        assert_eq!(
            normalize_url("https://example.com/clean?UTM_MEDIUM=email&utm_campaign=launch")
                .as_deref(),
            Some("https://example.com/clean")
        );
        assert_eq!(
            normalize_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=30").as_deref(),
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=30")
        );
        assert_eq!(normalize_url("javascript:alert(1)"), None);
        assert_eq!(
            normalize_url("https://example.com/read?FBCLID=1&GCLID=2&lang=en#sec").as_deref(),
            Some("https://example.com/read?lang=en#sec")
        );
        let clean_url = Url::parse("https://example.com/article?page=3&sort=asc").expect("url");
        assert_eq!(strip_tracking_params(&clean_url), clean_url);
        let plain_url = Url::parse("https://example.com/article").expect("url");
        assert_eq!(strip_tracking_params(&plain_url), plain_url);
    }

    #[test]
    fn resolves_relative_og_image_urls_against_base_and_rejects_unsafe_schemes() {
        let base = Url::parse("https://blog.example.com/2026/posts/rust.html").expect("base");

        let cases = [
            (
                "../images/hero.webp",
                Some("https://blog.example.com/2026/images/hero.webp"),
            ),
            (
                "assets/thumb.png",
                Some("https://blog.example.com/2026/posts/assets/thumb.png"),
            ),
            (
                "//cdn.example.com/og.jpg",
                Some("https://cdn.example.com/og.jpg"),
            ),
            ("javascript:alert(1)", None),
            ("java\tscript:alert(1)", None),
            ("vbscript:msgbox(1)", None),
            ("data:image/svg+xml,<svg/>", None),
            ("file:///etc/passwd", None),
            (
                "https://cdn.example.com/direct.png",
                Some("https://cdn.example.com/direct.png"),
            ),
            (
                "HTTPS://CDN.EXAMPLE.COM/upper.webp",
                Some("https://cdn.example.com/upper.webp"),
            ),
            ("ftp://files.example.com/image.png", None),
        ];

        for (content, expected) in cases {
            let html = format!(
                r#"<html><head><meta property="og:image" content="{content}" /></head><body><p>hi</p></body></html>"#
            );
            let extracted = extract_document(&html, Some(&base));
            assert_eq!(
                extracted.lead_image_url.as_deref(),
                expected,
                "og:image={content}"
            );
        }

        let rel_html =
            r#"<html><head><meta property="og:image" content="/cover.png" /></head></html>"#;
        assert_eq!(extract_document(rel_html, None).lead_image_url, None);
    }

    #[test]
    fn collapses_whitespace_across_nested_title_and_article_nodes() {
        let html = "<html>\
              <head><title>   Deep\t\tRust\n   Notes  </title></head>\
              <body>\
                <article>\
                  <p>  First   paragraph   with\t\ttabs </p>\
                  <p>\n\nSecond   <strong>bold</strong>  line   </p>\
                </article>\
              </body>\
            </html>";
        let extracted = extract_document(html, None);
        assert_eq!(extracted.title.as_deref(), Some("Deep Rust Notes"));
        assert_eq!(
            extracted.plain_text,
            "First paragraph with tabs Second bold line"
        );
    }

    #[test]
    fn rejects_oversized_html_before_dom_parsing() {
        let base = Url::parse("https://example.com/huge").expect("url");
        let small = "<html><head><title>Bounded</title></head><body><article><p>Hello world</p></article></body></html>";
        let rejected = extract_document_with_limit(small, Some(&base), 16);
        assert_eq!(rejected.kind, ItemKind::Article);
        assert_eq!(rejected.title, None);
        assert_eq!(rejected.article_html, None);
        assert_eq!(rejected.plain_text, "");
        assert_eq!(rejected.reading_minutes, 0);

        let accepted = extract_document_with_limit(small, Some(&base), small.len());
        assert_eq!(accepted.title.as_deref(), Some("Bounded"));
        assert_eq!(accepted.plain_text, "Hello world");

        let huge = "a".repeat(MAX_HTML_BYTES + 1);
        let huge_doc = extract_document(&huge, Some(&base));
        assert_eq!(huge_doc.plain_text, "");
        assert_eq!(sanitize_article_html(&huge, Some(&base)), "");
    }
}
