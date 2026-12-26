//! Tells content from clutter by the shape of a block: how much of it is text,
//! links, headings and pictures.

use std::sync::LazyLock;

use ego_tree::NodeId;
use regex::{Regex, RegexSet};
use scraper::{ElementRef, Html};

use crate::dom;
use crate::page::{self, count, css, has, length, raw_text};
use crate::selectors::{FOOTNOTE_INLINE_REFERENCES, FOOTNOTE_LISTS};

/// Words in the class or id of content.
const CONTENT: &[&str] = &[
    "admonition",
    "article",
    "content",
    "entry",
    "image",
    "img",
    "font",
    "figure",
    "figcaption",
    "pre",
    "main",
    "post",
    "story",
    "table",
];

/// Words in the text of clutter.
const NAVIGATION: &[&str] = &[
    "advertisement",
    "all rights reserved",
    "banner",
    "cookie",
    "comments",
    "copyright",
    "follow me",
    "follow us",
    "footer",
    "header",
    "homepage",
    "login",
    "menu",
    "more articles",
    "more like this",
    "most read",
    "nav",
    "navigation",
    "newsletter",
    "popular",
    "privacy",
    "recommended",
    "register",
    "related",
    "responses",
    "share",
    "sidebar",
    "sign in",
    "sign up",
    "signup",
    "social",
    "sponsored",
    "subscribe",
    "terms",
    "trending",
];

/// Words in the class or id of clutter.
const CLUTTER: &[&str] = &[
    "advert",
    "ad-",
    "ads",
    "banner",
    "cookie",
    "copyright",
    "footer",
    "header",
    "homepage",
    "menu",
    "nav",
    "newsletter",
    "popular",
    "privacy",
    "recommended",
    "related",
    "rights",
    "share",
    "sidebar",
    "social",
    "sponsored",
    "subscribe",
    "terms",
    "trending",
    "widget",
];

/// Whether a table is wide, centered or named as the page's content, as
/// tables that lay a page out are.
pub fn is_content_table(html: &Html, table: NodeId) -> bool {
    let attr = |name| dom::get_attr(html, table, name).unwrap_or_default();
    let width = attr("width");
    let digits = width.trim_start();
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    let class = attr("class").to_lowercase();
    digits[..end].parse::<u32>().is_ok_and(|width| width > 400)
        || attr("align") == "center"
        || class.contains("content")
        || class.contains("article")
}

/// A cell between others in a table that lays the page out.
fn is_center_cell(html: &Html, node_id: NodeId) -> bool {
    if !dom::is_tag(html, node_id, "td") {
        return false;
    }
    let mut above = dom::parent_element(html, node_id);
    while let Some(table) = above {
        if dom::is_tag(html, table, "table") {
            let cells = dom::descendant_elements_by_tag(html, table, "td");
            return is_content_table(html, table)
                && cells.first() != Some(&node_id)
                && cells.last() != Some(&node_id);
        }
        above = dom::parent_element(html, table);
    }
    false
}

/// How likely an element is to hold the content of its page.
#[expect(clippy::cast_precision_loss)]
pub fn score_element(html: &Html, node_id: NodeId) -> f64 {
    static DATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*\s+\d{1,2},?\s+\d{4}|\d{1,2}(?:st|nd|rd|th)?\s+(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*,?\s+\d{4})\b")
            .expect("a valid pattern")
    });
    static WRITER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:by|written by|author:)\s+[A-Za-z\s]+\b").expect("a valid pattern")
    });
    let Some(element) = html.tree.get(node_id).and_then(ElementRef::wrap) else {
        return 0.0;
    };
    let text = raw_text(element);
    let words = dom::count_words(&text);
    let mut score = words as f64;
    score += count(element, "p") as f64 * 10.0;
    score += text.matches(',').count() as f64;
    score -= count(element, "img") as f64 / words.max(1) as f64 * 3.0;
    let style = element.attr("style").unwrap_or_default();
    let class = element.attr("class").unwrap_or_default().to_lowercase();
    let is_right = style.contains("float: right")
        || style.contains("text-align: right")
        || element.attr("align") == Some("right");
    if is_right {
        score += 5.0;
    }
    if ["content", "article", "post"]
        .iter()
        .any(|name| class.contains(name))
    {
        score += 15.0;
    }
    let signs = [
        DATE.is_match(&text),
        WRITER.is_match(&text),
        has(element, FOOTNOTE_INLINE_REFERENCES),
        has(element, FOOTNOTE_LISTS),
        is_center_cell(html, node_id),
    ];
    score += signs.iter().filter(|sign| **sign).count() as f64 * 10.0;
    score -= count(element, "table") as f64 * 5.0;
    let linked: usize = element
        .select(css("a"))
        .map(|link| length(&raw_text(link)))
        .sum();
    let linked = linked as f64 / length(&text).max(1) as f64;
    score * (1.0 - linked.min(0.5))
}

fn names(element: ElementRef<'_>) -> [String; 2] {
    ["class", "id"].map(|name| element.attr(name).unwrap_or_default().to_lowercase())
}

/// Links to a person's page on a social site, as in a biography.
fn links_to_profile(element: ElementRef<'_>) -> bool {
    static PROFILE: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
        fancy_regex::Regex::new(
            r"(?i)\b(linkedin\.com/(in|company)/|twitter\.com/(?!intent\b)\w|x\.com/(?!intent\b)\w|facebook\.com/(?!share\b)\w|instagram\.com/\w|threads\.net/\w|mastodon\.\w)",
        )
        .expect("a valid pattern")
    });
    let mut links = element
        .select(css("a[href]"))
        .filter_map(|link| link.attr("href"));
    links.any(|link| PROFILE.is_match(link).unwrap_or(false))
}

/// Several headings with pictures and hardly a word between them are cards for
/// other articles.
fn is_card_grid(element: ElementRef<'_>, words: usize) -> bool {
    if !(3..500).contains(&words) {
        return false;
    }
    let headings: Vec<_> = element.select(css("h2, h3, h4")).collect();
    if headings.len() < 3 || element.select(css("img")).nth(1).is_none() {
        return false;
    }
    let in_headings: usize = headings.iter().map(|heading| page::words(*heading)).sum();
    words.saturating_sub(in_headings) < 20 * headings.len()
}

pub fn is_likely_content(element: ElementRef<'_>) -> bool {
    static NAVIGATION_HEADING: LazyLock<Regex> = LazyLock::new(|| {
        let words = NAVIGATION.join("|").replace(' ', r"\s+");
        Regex::new(&format!("(?i){words}")).expect("a valid pattern")
    });
    static CONTENTS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:table of )?contents$|^on this page$|^in this (?:article|guide|post)$")
            .expect("a valid pattern")
    });
    if matches!(
        element.attr("role"),
        Some("article" | "main" | "contentinfo")
    ) {
        return true;
    }
    let names = names(element);
    if CONTENT
        .iter()
        .any(|word| names.iter().any(|name| name.contains(word)))
        || has(element, "pre, table, figure, picture")
    {
        return true;
    }
    let text = raw_text(element);
    let words = dom::count_words(&text);
    let headings: Vec<_> = element
        .select(css("h1, h2, h3, h4, h5, h6"))
        .map(|heading| (heading, page::text(heading)))
        .collect();
    // Page builders wrap every heading in a block of its own.
    let is_only_heading = headings.first().is_some_and(|(_, heading)| {
        !heading.is_empty()
            && heading == text.trim()
            && !NAVIGATION_HEADING.is_match(heading)
            && !CONTENTS.is_match(heading)
    });
    if is_only_heading {
        return true;
    }
    let links = count(element, "a");
    if words < 1000 {
        let is_navigation = |heading: &str| NAVIGATION_HEADING.is_match(heading);
        // The title of the page marks an article, whose comments are a block
        // of their own.
        let has_title = headings.iter().any(|(heading, text)| {
            heading.value().name() == "h1" && !text.is_empty() && !is_navigation(text)
        });
        let is_clutter = !has_title && headings.iter().any(|(_, text)| is_navigation(text));
        if is_clutter && (words < 200 || links * 5 > words) {
            return false;
        }
    }
    if is_card_grid(element, words) || (words < 80 && links_to_profile(element)) {
        return false;
    }
    let blocks = count(element, "p") + count(element, "li");
    (words > 50 && blocks > 1)
        || words > 100
        || (words > 30 && blocks > 0)
        || (words >= 10 && text.contains(['.', '?', '!']) && links * 10 < words)
}

/// Below zero for a block that is most likely clutter.
pub fn score_non_content(element: ElementRef<'_>) -> i64 {
    static WORDS: LazyLock<RegexSet> = LazyLock::new(|| {
        let words = NAVIGATION
            .iter()
            .map(|word| format!(r"(?i)\b{}\b", word.replace(' ', r"\s+")));
        RegexSet::new(words).expect("valid patterns")
    });
    static BYLINE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\bBy\s+[A-Z]").expect("a valid pattern"));
    // Elements side by side run into each other in the text.
    static DATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*\s+\d{1,2}|\d{1,2}(?:st|nd|rd|th)?\s+(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*)")
            .expect("a valid pattern")
    });
    let notes = css(FOOTNOTE_LISTS);
    if has(element, FOOTNOTE_LISTS)
        || page::with_ancestors(element).any(|above| notes.matches(&above))
    {
        return 0;
    }
    let text = raw_text(element);
    let words = dom::count_words(&text);
    if words < 3 {
        return 0;
    }
    let counted = |count: usize| i64::try_from(count).unwrap_or(i64::MAX);
    let mut score = counted(text.matches(',').count());
    score -= 10 * counted(WORDS.matches(&text).iter().count());
    let links: Vec<_> = element.select(css("a")).collect();
    if links.len() * 2 > words {
        score -= 15;
    }
    if links.len() > 1 && words < 80 {
        let linked: usize = links.iter().map(|link| length(&raw_text(*link))).sum();
        if linked * 5 > length(&text) * 4 {
            score -= 15;
        }
    }
    let lists = count(element, "ul") + count(element, "ol");
    if lists > 0 && links.len() > lists * 3 {
        score -= 10;
    }
    if words < 80 && links_to_profile(element) {
        score -= 15;
    }
    if words < 15 && BYLINE.is_match(&text) && DATE.is_match(&text) {
        score -= 10;
    }
    if is_card_grid(element, words) {
        score -= 15;
    }
    let names = names(element);
    let is_named = |word: &&&str| names.iter().any(|name| name.contains(**word));
    score - 8 * counted(CLUTTER.iter().filter(is_named).count())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(html: &str, check: impl Fn(ElementRef<'_>) -> bool) -> bool {
        let html = Html::parse_fragment(html);
        html.select(css("div")).next().is_some_and(check)
    }

    #[test]
    fn content_is_told_by_its_shape() {
        let prose = "Ink dries slowly on cold days, and nobody knows quite why it does.";
        for content in [
            format!("<div>{prose}</div>"),
            "<div class=widget><h2>How ink dries</h2></div>".to_string(),
            "<div><table></table></div>".to_string(),
            format!("<div><h1>Ink</h1><p>{prose} {prose} {prose}</p><h2>Comments</h2></div>"),
        ] {
            assert!(block(&content, is_likely_content), "{content}");
        }
        for clutter in [
            "<div><h2>Related articles</h2></div>".to_string(),
            format!("<div><h3>Most read</h3><p>{prose}</p><p>{prose}</p></div>"),
            format!(r#"<div>{prose} <a href="https://x.com/ann">Ann</a></div>"#),
        ] {
            assert!(!block(&clutter, is_likely_content), "{clutter}");
        }
    }

    #[test]
    fn clutter_scores_below_zero() {
        let is_low = |element: ElementRef<'_>| score_non_content(element) < 0;
        for clutter in [
            "<div>Sign up to our newsletter</div>",
            "<div><a>One</a> <a>Two</a> <a>Three</a></div>",
            "<div class=share-buttons>Send this page on</div>",
            "<div>By Ann Lee, May 4</div>",
        ] {
            assert!(block(clutter, is_low), "{clutter}");
        }
        assert!(!block("<div>Ink, paper and pens</div>", is_low));
    }
}
