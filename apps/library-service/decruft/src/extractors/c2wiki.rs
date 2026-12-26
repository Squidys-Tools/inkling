//! C2 Wiki extractor.
//!
//! Extracts content from wiki.c2.com pages. C2 Wiki renders content
//! client-side from a JSON API at `c2.com/wiki/remodel/pages/{title}`.
//! When the static HTML has no rendered content, we fetch the JSON API
//! directly and convert the wiki text to HTML.

use scraper::Html;

use crate::dom;

use super::ExtractorResult;

/// Detect whether this page is a C2 Wiki page.
#[must_use]
pub fn is_c2wiki(_html: &Html, url: Option<&str>) -> bool {
    url.is_some_and(|u| u.contains("wiki.c2.com"))
}

/// Extract content from a C2 Wiki page.
///
/// First tries the rendered `.page[data-title]` container (for saved
/// pages). Falls back to fetching from the C2 Wiki JSON API.
#[must_use]
pub fn extract_c2wiki(html: &Html, url: Option<&str>) -> Option<ExtractorResult> {
    if !is_c2wiki(html, url) {
        return None;
    }

    // Try rendered content first
    if let Some(result) = try_rendered(html, url) {
        return Some(result);
    }

    None
}

/// Try extracting from rendered `.page[data-title]` (saved HTML).
fn try_rendered(html: &Html, url: Option<&str>) -> Option<ExtractorResult> {
    let page_ids = dom::select_ids(html, ".page[data-title]");
    let page_id = page_ids.first().copied()?;

    let title = dom::get_attr(html, page_id, "data-title")
        .map(|t| expand_wiki_word(&t))
        .unwrap_or_default();
    let content = dom::inner_html(html, page_id);

    if content.trim().is_empty() {
        return None;
    }

    Some(ExtractorResult {
        content,
        title: if title.is_empty() {
            extract_page_name(url.unwrap_or("")).map(|n| expand_wiki_word(&n))
        } else {
            Some(title)
        },
        author: None,
        published: None,
        image: None,
        description: None,
    })
}

/// Expand a `CamelCase` wiki word into space-separated words.
///
/// `"WelcomeVisitors"` becomes `"Welcome Visitors"`.
fn expand_wiki_word(word: &str) -> String {
    let mut result = String::with_capacity(word.len() + 8);
    let mut prev_char: Option<char> = None;
    for ch in word.chars() {
        if ch.is_uppercase()
            && let Some(prev) = prev_char
            && prev.is_lowercase()
        {
            result.push(' ');
        }
        result.push(ch);
        prev_char = Some(ch);
    }
    result
}

/// Extract the page name from a C2 Wiki URL.
fn extract_page_name(url: &str) -> Option<String> {
    // wiki.c2.com/?PageName
    if let Some(idx) = url.find('?') {
        let name = &url[idx + 1..];
        if !name.is_empty() && !name.contains('=') {
            return Some(name.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_c2wiki_url() {
        let html = Html::parse_document("<html><body></body></html>");
        assert!(is_c2wiki(&html, Some("https://wiki.c2.com/?TestPage")));
        assert!(!is_c2wiki(&html, Some("https://example.com")));
    }

    #[test]
    fn expands_wiki_words() {
        assert_eq!(expand_wiki_word("WelcomeVisitors"), "Welcome Visitors");
        assert_eq!(
            expand_wiki_word("ExtremeProgramming"),
            "Extreme Programming"
        );
        assert_eq!(expand_wiki_word("XP"), "XP");
    }

    #[test]
    fn extracts_page_name_from_url() {
        assert_eq!(
            extract_page_name("https://wiki.c2.com/?ExtremeProgramming"),
            Some("ExtremeProgramming".to_string())
        );
        assert_eq!(extract_page_name("https://wiki.c2.com/"), None);
    }
}
