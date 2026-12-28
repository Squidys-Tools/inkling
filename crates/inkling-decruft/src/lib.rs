//! Modular pure-Rust readability and article decrufting crate built on `scraper 0.29`
//! and `ammonia`, extracting JSON-LD metadata, scoring candidate containers, and
//! outputting clean reader HTML + plain text.

pub mod schema_org;
pub mod scorer;

use schema_org::{SchemaOrgMeta, extract_schema_org};
use scorer::pick_best_article_html;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use url::Url;

static OG_TITLE_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("meta[property='og:title']").expect("valid selector"));
static TITLE_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("title").expect("valid selector"));
static OG_DESC_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("meta[property='og:description']").expect("valid selector"));
static META_DESC_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("meta[name='description']").expect("valid selector"));
static META_AUTHOR_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("meta[name='author']").expect("valid selector"));
static PUBLISHED_TIME_SELECTOR: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("meta[property='article:published_time']").expect("valid selector")
});
static OG_IMAGE_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("meta[property='og:image']").expect("valid selector"));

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
    let ld: SchemaOrgMeta = if contains_ascii_ci(raw_html, "ld+json") {
        extract_schema_org(&doc)
    } else {
        SchemaOrgMeta::default()
    };

    let title = ld
        .headline
        .or_else(|| meta_content(&doc, &OG_TITLE_SELECTOR))
        .or_else(|| text_first(&doc, &TITLE_SELECTOR))
        .map(|t| clean_extracted_text(&t))
        .filter(|t| !t.is_empty());
    let description = ld
        .description
        .or_else(|| meta_content(&doc, &OG_DESC_SELECTOR))
        .or_else(|| meta_content(&doc, &META_DESC_SELECTOR))
        .map(|d| clean_extracted_text(&d))
        .filter(|d| !d.is_empty());
    let author = ld
        .author
        .or_else(|| meta_content(&doc, &META_AUTHOR_SELECTOR))
        .map(|a| clean_extracted_text(&a))
        .filter(|a| !a.is_empty());
    let published_date = ld
        .date_published
        .or_else(|| meta_content(&doc, &PUBLISHED_TIME_SELECTOR));
    let lead_image_url = ld
        .image
        .or_else(|| meta_content(&doc, &OG_IMAGE_SELECTOR))
        .and_then(|raw| resolve_url(base_url, &raw));

    let (reader_html, plain_text) = match pick_best_article_html(&doc) {
        Some((html, text)) => (Some(ammonia::clean(&html)), clean_extracted_text(&text)),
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

/// Strips zero-width invisible characters (`\u{200B}`, `\u{200C}`, `\u{200D}`,
/// `\u{FEFF}`, `\u{00AD}`, `\u{2060}`), normalizes horizontal whitespace and line
/// endings, and collapses excessive blank lines to at most a single empty line.
#[must_use]
pub fn clean_extracted_text(raw: &str) -> String {
    let stripped: String = raw
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}' | '\u{00AD}' | '\u{2060}'
            )
        })
        .collect();
    let normalized = stripped.replace("\r\n", "\n").replace('\r', "\n");

    let mut out = String::with_capacity(normalized.len());
    let mut consecutive_blanks = 0_usize;
    for line in normalized.lines() {
        let trimmed = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if trimmed.is_empty() {
            if !out.is_empty() && consecutive_blanks == 0 {
                out.push('\n');
            }
            consecutive_blanks += 1;
        } else {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&trimmed);
            consecutive_blanks = 0;
        }
    }
    out.trim().to_owned()
}

fn meta_content(doc: &Html, selector: &Selector) -> Option<String> {
    let val = doc.select(selector).next()?.value().attr("content")?.trim();
    (!val.is_empty()).then(|| val.to_owned())
}

fn text_first(doc: &Html, selector: &Selector) -> Option<String> {
    let raw: String = doc.select(selector).next()?.text().collect();
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[must_use]
fn contains_ascii_ci(haystack: &str, needle: &str) -> bool {
    let needle_bytes = needle.as_bytes();
    if needle_bytes.is_empty() {
        return true;
    }
    haystack
        .as_bytes()
        .windows(needle_bytes.len())
        .any(|window| window.eq_ignore_ascii_case(needle_bytes))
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

    #[test]
    fn cached_selectors_extract_meta_fallbacks_consistently_across_calls() {
        let base = Url::parse("https://docs.example.com/guide/1").expect("url");
        let html = r#"<html><head>
            <meta property="og:title" content="Cached Selector Guide" />
            <meta name="description" content="Fallback description text." />
            <meta name="author" content="Linus" />
            <meta property="article:published_time" content="2026-02-20" />
            <meta property="og:image" content="/banner.webp" />
        </head><body><main><p>First paragraph with enough readable content to pass scoring threshold easily.</p></main></body></html>"#;

        for _ in 0..2 {
            let page = decruft_html(html, Some(&base));
            assert_eq!(page.title.as_deref(), Some("Cached Selector Guide"));
            assert_eq!(
                page.description.as_deref(),
                Some("Fallback description text.")
            );
            assert_eq!(page.author.as_deref(), Some("Linus"));
            assert_eq!(page.published_date.as_deref(), Some("2026-02-20"));
            assert_eq!(
                page.lead_image_url.as_deref(),
                Some("https://docs.example.com/banner.webp")
            );
        }
    }

    #[test]
    fn strips_zero_width_characters_and_collapses_excessive_blank_lines() {
        let dirty = "\u{FEFF}First\u{200B} para\u{00AD}graph   with   spaces.\r\n\r\n\r\n\r\nSecond\u{200D} line.\n\n\n\nThird line.\u{200B}";
        let cleaned = clean_extracted_text(dirty);
        assert_eq!(
            cleaned,
            "First paragraph with spaces.\n\nSecond line.\n\nThird line."
        );
        assert!(!cleaned.contains('\u{200B}'));
        assert!(!cleaned.contains('\u{FEFF}'));
        assert!(!cleaned.contains('\u{00AD}'));

        let html = "<html><head><title>\u{FEFF}Clean\u{200B} Title</title></head>\
            <body><article><p>Alpha\u{200B} beta\u{00AD} gamma delta epsilon zeta eta theta iota kappa.</p>\
            <p>\n\n\n\nSecond\u{FEFF} paragraph with plenty of readable words for scoring.</p></article></body></html>";
        let page = decruft_html(html, None);
        assert_eq!(page.title.as_deref(), Some("Clean Title"));
        assert!(!page.plain_text.contains('\u{200B}'));
        assert!(!page.plain_text.contains('\u{FEFF}'));
        assert!(!page.plain_text.contains('\u{00AD}'));
        assert!(!page.plain_text.contains("\n\n\n"));
    }
}
