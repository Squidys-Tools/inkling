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

/// Maximum raw HTML byte size accepted before DOM parsing (5 MiB).
pub const MAX_HTML_BYTES: usize = 5 * 1024 * 1024;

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

/// Decrufts an HTML page into structured metadata, sanitized reader HTML, and plain text,
/// rejecting inputs larger than `MAX_HTML_BYTES` before DOM parsing.
#[must_use]
pub fn decruft_html(raw_html: &str, base_url: Option<&Url>) -> DecruftedPage {
    decruft_html_with_limit(raw_html, base_url, MAX_HTML_BYTES)
}

/// Decrufts an HTML page while enforcing an explicit `max_html_bytes` cap before DOM parsing.
#[must_use]
pub fn decruft_html_with_limit(
    raw_html: &str,
    base_url: Option<&Url>,
    max_html_bytes: usize,
) -> DecruftedPage {
    if raw_html.len() > max_html_bytes {
        return DecruftedPage {
            title: None,
            description: None,
            author: None,
            published_date: None,
            lead_image_url: None,
            isbn: None,
            reader_html: None,
            plain_text: String::new(),
            word_count: 0,
            reading_minutes: 0,
        };
    }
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

    let (reader_html, plain_text, word_count) = match pick_best_article_html(&doc) {
        Some((html, text)) => {
            let (cleaned, words) = clean_extracted_text_and_count_words(&text);
            (Some(ammonia::clean(&html)), cleaned, words)
        }
        None => (None, String::new(), 0),
    };
    let reading_minutes = reading_minutes_for_words(word_count);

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

/// Computes estimated reading time in minutes (at 220 WPM) from a word count.
#[must_use]
pub const fn reading_minutes_for_words(word_count: usize) -> u32 {
    const WORDS_PER_MINUTE: usize = 220;
    if word_count == 0 {
        return 0;
    }
    let minutes = word_count.div_ceil(WORDS_PER_MINUTE);
    if minutes > u32::MAX as usize {
        1
    } else {
        #[allow(clippy::cast_possible_truncation)]
        {
            minutes as u32
        }
    }
}

/// Counts whitespace-delimited words and computes reading minutes in a single zero-alloc scan.
#[must_use]
pub fn word_count_and_reading_minutes(text: &str) -> (usize, u32) {
    let mut words = 0_usize;
    let mut in_word = false;
    if text.is_ascii() {
        for &byte in text.as_bytes() {
            if byte.is_ascii_whitespace() {
                in_word = false;
            } else if !in_word {
                words += 1;
                in_word = true;
            }
        }
    } else {
        for ch in text.chars() {
            if ch.is_whitespace() {
                in_word = false;
            } else if !in_word {
                words += 1;
                in_word = true;
            }
        }
    }
    (words, reading_minutes_for_words(words))
}

#[must_use]
fn clean_extracted_text_and_count_words_ascii(raw: &str) -> (String, usize) {
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut word_count = 0_usize;
    let mut line_has_content = false;
    let mut pending_space = false;
    let mut pending_newlines = 0_u8;
    let mut i = 0_usize;

    while i < len {
        let b = bytes[i];
        if b == b'\r' {
            if line_has_content {
                pending_newlines = 1;
                line_has_content = false;
            } else if !out.is_empty() {
                pending_newlines = 2;
            }
            pending_space = false;
            i += 1;
            if i < len && bytes[i] == b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'\n' {
            if line_has_content {
                pending_newlines = 1;
                line_has_content = false;
            } else if !out.is_empty() {
                pending_newlines = 2;
            }
            pending_space = false;
            i += 1;
            continue;
        }
        if b.is_ascii_whitespace() || b == 0x0B {
            if line_has_content {
                pending_space = true;
            }
            i += 1;
            while i < len && (bytes[i] == b' ' || bytes[i] == b'\t') {
                i += 1;
            }
            continue;
        }

        let start = i;
        i += 1;
        while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != 0x0B {
            i += 1;
        }

        if !line_has_content {
            if !out.is_empty() {
                if pending_newlines >= 2 {
                    out.push_str("\n\n");
                } else {
                    out.push('\n');
                }
            }
            pending_newlines = 0;
            line_has_content = true;
            word_count += 1;
        } else if pending_space {
            out.push(' ');
            pending_space = false;
            word_count += 1;
        }
        out.push_str(&raw[start..i]);
    }

    (out, word_count)
}

#[must_use]
fn clean_extracted_text_and_count_words(raw: &str) -> (String, usize) {
    if raw.is_ascii() {
        return clean_extracted_text_and_count_words_ascii(raw);
    }
    let mut out = String::with_capacity(raw.len());
    let mut word_count = 0_usize;
    let mut line_has_content = false;
    let mut pending_space = false;
    let mut pending_newlines = 0_u8;
    let mut prev_was_cr = false;

    for ch in raw.chars() {
        if matches!(
            ch,
            '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}' | '\u{00AD}' | '\u{2060}'
        ) {
            continue;
        }
        if ch == '\r' {
            if line_has_content {
                pending_newlines = 1;
                line_has_content = false;
            } else if !out.is_empty() {
                pending_newlines = 2;
            }
            pending_space = false;
            prev_was_cr = true;
            continue;
        }
        if ch == '\n' {
            if prev_was_cr {
                prev_was_cr = false;
                continue;
            }
            if line_has_content {
                pending_newlines = 1;
                line_has_content = false;
            } else if !out.is_empty() {
                pending_newlines = 2;
            }
            pending_space = false;
            continue;
        }
        prev_was_cr = false;
        if ch.is_whitespace() {
            if line_has_content {
                pending_space = true;
            }
            continue;
        }

        if !line_has_content {
            if !out.is_empty() {
                if pending_newlines >= 2 {
                    out.push_str("\n\n");
                } else {
                    out.push('\n');
                }
            }
            pending_newlines = 0;
            line_has_content = true;
            word_count += 1;
        } else if pending_space {
            out.push(' ');
            pending_space = false;
            word_count += 1;
        }
        out.push(ch);
    }

    (out, word_count)
}

/// Cleans extracted article text into normalized paragraphs.
///
/// Strips zero-width invisible characters (`\u{200B}`, `\u{200C}`, `\u{200D}`,
/// `\u{FEFF}`, `\u{00AD}`, `\u{2060}`), normalizes horizontal whitespace and line
/// endings, and collapses excessive blank lines to at most a single empty line.
#[must_use]
pub fn clean_extracted_text(raw: &str) -> String {
    clean_extracted_text_and_count_words(raw).0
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

    #[test]
    fn computes_word_count_and_reading_time_in_single_pass() {
        assert_eq!(word_count_and_reading_minutes(""), (0, 0));
        assert_eq!(word_count_and_reading_minutes("   \t\n  "), (0, 0));
        assert_eq!(word_count_and_reading_minutes("hello world"), (2, 1));
        assert_eq!(word_count_and_reading_minutes("café\u{00A0}naïve"), (2, 1));

        let words_220 = "rust ".repeat(220);
        assert_eq!(word_count_and_reading_minutes(&words_220), (220, 1));
        let words_221 = "rust ".repeat(221);
        assert_eq!(word_count_and_reading_minutes(&words_221), (221, 2));

        let (cleaned, count) = clean_extracted_text_and_count_words(
            "  Alpha\u{200B}beta   gamma\r\n\r\n\r\nDelta   epsilon  ",
        );
        assert_eq!(cleaned, "Alphabeta gamma\n\nDelta epsilon");
        assert_eq!(count, 4);
    }

    #[test]
    fn rejects_oversized_html_before_dom_parsing() {
        let html = "<html><head><title>Small</title></head><body><article><p>Long enough readable paragraph to verify limit checks cleanly.</p></article></body></html>";
        let capped = decruft_html_with_limit(html, None, 24);
        assert_eq!(capped.title, None);
        assert_eq!(capped.reader_html, None);
        assert_eq!(capped.plain_text, "");
        assert_eq!(capped.word_count, 0);

        let huge = "x".repeat(MAX_HTML_BYTES + 1);
        let empty = decruft_html(&huge, None);
        assert_eq!(empty.plain_text, "");
        assert_eq!(empty.word_count, 0);
    }
}
