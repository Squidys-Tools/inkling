//! HTML metadata, OpenGraph/JSON-LD, and readable article body extraction.

use crate::sanitize::sanitize_article_html;
use inkling_protocol::ItemKind;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use url::Url;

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

/// Classifies a URL into an `ItemKind` based on host/path signals.
pub fn classify_url(url: &Url) -> ItemKind {
    let host = url.host_str().map_or_default(str::to_ascii_lowercase);
    let path = url.path().to_ascii_lowercase();

    if matches!(
        host.as_str(),
        "x.com" | "www.x.com" | "twitter.com" | "www.twitter.com"
    ) && path.contains("/status/")
    {
        return ItemKind::Post;
    }
    if host == "youtube.com"
        || host == "www.youtube.com"
        || host == "youtu.be"
        || host == "vimeo.com"
        || host == "www.vimeo.com"
    {
        return ItemKind::Video;
    }
    if path.rsplit('.').next() == Some("pdf") {
        return ItemKind::Pdf;
    }
    ItemKind::Article
}

/// Extracts metadata, sanitized reader HTML, plain text, and reading time from HTML.
pub fn extract_document(raw_html: &str, page_url: Option<&Url>) -> ExtractedDocument {
    let doc = Html::parse_document(raw_html);
    let kind = page_url.map_or(ItemKind::Article, classify_url);

    let title = meta_content(&doc, "meta[property='og:title']")
        .or_else(|| meta_content(&doc, "meta[name='twitter:title']"))
        .or_else(|| first_text(&doc, "title"));

    let description = meta_content(&doc, "meta[property='og:description']")
        .or_else(|| meta_content(&doc, "meta[name='description']"));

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
    if let Ok(abs) = Url::parse(raw) {
        return Some(abs.into());
    }
    base.and_then(|b| b.join(raw).ok()).map(String::from)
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
}
