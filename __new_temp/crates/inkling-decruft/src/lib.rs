//! Modular pure-Rust readability and article decrufting crate built on `scraper 0.29`
//! and `ammonia`, extracting JSON-LD metadata, scoring candidate containers, and
//! outputting clean reader HTML + plain text.

pub mod schema_org;
pub mod scorer;

use schema_org::{SchemaOrgMeta, extract_schema_org};
use scorer::pick_best_article_html;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecruftedPage {
    pub title: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub published_date: Option<String>,
    pub lead_image_url: Option<String>,
    pub isbn: Option<String>,
    pub reader_html: Option<String>,
    pub plain_text: String,
    pub word_count: usize,
    pub reading_minutes: u32,
}

/// Decrufts an HTML page into structured metadata, sanitized reader HTML, and plain text.
#[must_use]
pub fn decruft_html(raw_html: &str, base_url: Option<&Url>) -> DecruftedPage {
    let doc = Html::parse_document(raw_html);
    let ld: SchemaOrgMeta = extract_schema_org(&doc);

    let title = ld
        .headline
        .or_else(|| meta_content(&doc, "meta[property='og:title']"))
        .or_else(|| text_first(&doc, "title"));
    let description = ld
        .description
        .or_else(|| meta_content(&doc, "meta[property='og:description']"))
        .or_else(|| meta_content(&doc, "meta[name='description']"));
    let author = ld
        .author
        .or_else(|| meta_content(&doc, "meta[name='author']"));
    let published_date = ld
        .date_published
        .or_else(|| meta_content(&doc, "meta[property='article:published_time']"));
    let lead_image_url = ld
        .image
        .or_else(|| meta_content(&doc, "meta[property='og:image']"))
        .and_then(|raw| resolve_url(base_url, &raw));

    let (reader_html, plain_text) = match pick_best_article_html(&doc) {
        Some((html, text)) => (Some(ammonia::clean(&html)), text),
        None => (None, String::new()),
    };

    let word_count = plain_text.split_whitespace().count();
    let reading_minutes = u32::try_from(word_count.div_ceil(220))
        .unwrap_or(1)
        .max(u32::from(word_count > 0));

    DecruftedPage {
        title,
        description,
        author,
        published_date,
        lead_image_url,
        isbn: ld.isbn,
        reader_html,
        plain_text,
        word_count,
        reading_minutes,
    }
}

fn meta_content(doc: &Html, selector: &str) -> Option<String> {
    let sel = Selector::parse(selector).ok()?;
    let val = doc.select(&sel).next()?.value().attr("content")?.trim();
    (!val.is_empty()).then(|| val.to_owned())
}

fn text_first(doc: &Html, selector: &str) -> Option<String> {
    let sel = Selector::parse(selector).ok()?;
    let raw: String = doc.select(&sel).next()?.text().collect();
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn resolve_url(base: Option<&Url>, raw: &str) -> Option<String> {
    if let Ok(abs) = Url::parse(raw) {
        return matches!(abs.scheme(), "http" | "https").then(|| abs.into());
    }
    let joined = base?.join(raw).ok()?;
    matches!(joined.scheme(), "http" | "https").then(|| joined.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_json_ld_and_scores_article_over_sidebar_chrome() {
        let html = r#"<!doctype html>
        <html>
          <head>
            <title>Fallback Title</title>
            <script type="application/ld+json">
              {"@type":"Article","headline":"Clean Rust Readability","author":{"name":"Ada"},"datePublished":"2026-01-10","image":"/hero.png"}
            </script>
          </head>
          <body>
            <nav class="sidebar">Menu links that should not win scoring.</nav>
            <article class="prose">
              <h1>Clean Rust Readability</h1>
              <p>Modular Rust crates eliminate monoliths while preserving crisp readability extraction for every saved page in your library.</p>
              <p>Using ammonia guarantees untrusted scripts and event handlers never survive into the sanitized reader view.</p>
              <script>alert("xss")</script>
            </article>
          </body>
        </html>"#;

        let base = Url::parse("https://example.com/posts/1").expect("url");
        let page = decruft_html(html, Some(&base));
        assert_eq!(page.title.as_deref(), Some("Clean Rust Readability"));
        assert_eq!(page.author.as_deref(), Some("Ada"));
        assert_eq!(
            page.lead_image_url.as_deref(),
            Some("https://example.com/hero.png")
        );
        let reader = page.reader_html.expect("reader html");
        assert!(reader.contains("Modular Rust crates"));
        assert!(!reader.contains("<script"));
        assert!(page.word_count >= 20);
        assert_eq!(page.reading_minutes, 1);
    }
}
