//! HTML metadata, OpenGraph/JSON-LD, and readable article body extraction.

use crate::providers::classify_url;
use crate::sanitize::sanitize_article_html;
use inkling_protocol::ItemKind;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use url::Url;

/// Maximum byte length retained for extracted document titles.
pub const MAX_TITLE_BYTES: usize = 512;
/// Maximum byte length retained for extracted document descriptions/excerpts.
pub const MAX_DESCRIPTION_BYTES: usize = 2048;

/// Truncates `input` to at most `max_bytes` bytes without splitting a multi-byte UTF-8 character.
#[must_use]
pub fn truncate_utf8(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    input[..end].trim_end().to_owned()
}

const TRACKING_PARAMS: &[&str] = &[
    "fbclid", "gclid", "gbraid", "wbraid", "dclid", "msclkid", "mc_cid", "mc_eid", "igshid",
    "yclid", "_hsenc", "_hsmi",
];

/// Returns `true` when `key` is a known analytics or ad-click tracking query parameter.
#[must_use]
fn is_tracking_param(key: &str) -> bool {
    key.as_bytes()
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"utm_"))
        || TRACKING_PARAMS
            .iter()
            .any(|param| key.eq_ignore_ascii_case(param))
}

#[must_use]
fn has_tracking_params(url: &Url) -> bool {
    url.query().is_some() && url.query_pairs().any(|(k, _)| is_tracking_param(&k))
}

fn strip_tracking_params_in_place(url: &mut Url) {
    if !has_tracking_params(url) {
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
    let mut parsed = Url::parse(raw.trim()).ok()?;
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
}

/// Extracts metadata, sanitized reader HTML, plain text, and reading time from HTML.
pub fn extract_document(raw_html: &str, page_url: Option<&Url>) -> ExtractedDocument {
    let doc = Html::parse_document(raw_html);
    let kind = page_url.map_or(ItemKind::Article, classify_url);

    let title = meta_content(&doc, "meta[property='og:title']")
        .or_else(|| meta_content(&doc, "meta[name='twitter:title']"))
        .or_else(|| first_text(&doc, "title"))
        .map(|t| truncate_utf8(&t, MAX_TITLE_BYTES))
        .filter(|t| !t.is_empty());

    let description = meta_content(&doc, "meta[property='og:description']")
        .or_else(|| meta_content(&doc, "meta[name='description']"))
        .map(|d| truncate_utf8(&d, MAX_DESCRIPTION_BYTES))
        .filter(|d| !d.is_empty());

    let author = meta_content(&doc, "meta[name='author']")
        .or_else(|| meta_content(&doc, "meta[property='article:author']"));

    let published_date = meta_content(&doc, "meta[property='article:published_time']")
        .or_else(|| meta_content(&doc, "meta[name='date']"));

    let lead_image_url = meta_content(&doc, "meta[property='og:image']")
        .or_else(|| meta_content(&doc, "meta[name='twitter:image']"))
        .and_then(|raw| resolve_url(page_url, &raw));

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
    }
}

fn meta_content(doc: &Html, selector: &str) -> Option<String> {
    let sel = Selector::parse(selector).ok()?;
    let el = doc.select(&sel).next()?;
    let content = el.value().attr("content")?.trim();
    if content.is_empty() {
        None
    } else {
        Some(content.to_owned())
    }
}

fn first_text(doc: &Html, selector: &str) -> Option<String> {
    let sel = Selector::parse(selector).ok()?;
    let el = doc.select(&sel).next()?;
    let text = el.text().collect::<Vec<_>>().join(" ");
    let normalized = collapse_whitespace(&text);
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

fn pick_main_html(doc: &Html) -> Option<String> {
    for candidate in ["article", "main", "[role='main']", "body"] {
        if let Ok(sel) = Selector::parse(candidate)
            && let Some(el) = doc.select(&sel).next()
        {
            let html = el.inner_html();
            if !html.trim().is_empty() {
                return Some(html);
            }
        }
    }
    None
}

fn resolve_url(base: Option<&Url>, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let resolved = Url::parse(trimmed)
        .ok()
        .or_else(|| base.and_then(|b| b.join(trimmed).ok()))?;
    if !matches!(resolved.scheme(), "http" | "https") || resolved.host_str().is_none() {
        return None;
    }
    Some(resolved.into())
}

fn extract_plain_text(html: &str) -> String {
    let fragment = Html::parse_fragment(html);
    let raw = fragment.root_element().text().collect::<Vec<_>>().join(" ");
    collapse_whitespace(&raw)
}

fn collapse_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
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
        // 3-byte CJK, 4-byte emoji, and 2-byte accented characters.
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

        // Direct boundary checks where max_bytes lands inside a 4-byte emoji.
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
        // No dangling '?' when only tracking params were present.
        assert_eq!(
            normalize_url("https://example.com/clean?UTM_MEDIUM=email&utm_campaign=launch")
                .as_deref(),
            Some("https://example.com/clean")
        );
        // Non-tracking URLs remain intact.
        assert_eq!(
            normalize_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=30").as_deref(),
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=30")
        );
        assert_eq!(normalize_url("javascript:alert(1)"), None);
        // Mixed-case tracking parameters are matched without allocation, while
        // URLs with no query or only non-tracking queries pass through intact.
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
            ("data:image/svg+xml,<svg/>", None),
            ("file:///etc/passwd", None),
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

        // Without a base URL, relative og:image resolves cleanly to None.
        let rel_html =
            r#"<html><head><meta property="og:image" content="/cover.png" /></head></html>"#;
        assert_eq!(extract_document(rel_html, None).lead_image_url, None);
    }
}
