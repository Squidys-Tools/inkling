use scraper::{ElementRef, Html, Selector};
use std::sync::LazyLock;

static CANDIDATE_SELECTORS: LazyLock<[Selector; 5]> = LazyLock::new(|| {
    [
        Selector::parse("article").expect("valid article selector"),
        Selector::parse("main").expect("valid main selector"),
        Selector::parse("[role='main']").expect("valid role=main selector"),
        Selector::parse("section").expect("valid section selector"),
        Selector::parse("div").expect("valid div selector"),
    ]
});

static BLOCK_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("p, pre, blockquote, li").expect("valid block selector"));

const NEGATIVE_HINTS: &[&str] = &[
    "nav",
    "footer",
    "sidebar",
    "comment",
    "breadcrumb",
    "cookie",
    "banner",
    "promo",
    "subscribe",
    "share",
    "social",
    "related",
    "modal",
    "menu",
    "header",
];

const POSITIVE_HINTS: &[&str] = &[
    "article", "content", "post", "entry", "story", "markdown", "prose", "body", "main",
];

/// Maximum candidate containers inspected during readability scoring.
pub const MAX_CANDIDATE_NODES: usize = 5_000;
/// Maximum text block descendants inspected per candidate container.
pub const MAX_BLOCK_NODES_PER_CANDIDATE: usize = 2_000;
/// Maximum cumulative text blocks scored across the entire document.
pub const MAX_TOTAL_SCORED_BLOCKS: usize = 50_000;

/// Selects the highest-scoring readable HTML container from a parsed document.
#[must_use]
pub fn pick_best_article_html(doc: &Html) -> Option<(String, String)> {
    pick_best_article_html_bounded(
        doc,
        MAX_CANDIDATE_NODES,
        MAX_BLOCK_NODES_PER_CANDIDATE,
        MAX_TOTAL_SCORED_BLOCKS,
    )
}

/// Selects the highest-scoring readable HTML container while enforcing explicit node-count bounds.
#[must_use]
pub fn pick_best_article_html_bounded(
    doc: &Html,
    max_candidates: usize,
    max_blocks_per_candidate: usize,
    max_total_blocks: usize,
) -> Option<(String, String)> {
    let mut best_score = 0_i64;
    let mut best_el: Option<ElementRef<'_>> = None;
    let mut best_text = String::new();
    let mut block_buf = String::with_capacity(256);
    let mut visited_candidates = 0_usize;
    let mut total_blocks = 0_usize;

    'outer: for sel in &*CANDIDATE_SELECTORS {
        for el in doc.select(sel) {
            if visited_candidates >= max_candidates || total_blocks >= max_total_blocks {
                break 'outer;
            }
            visited_candidates += 1;
            let (score, plain) = score_element(
                el,
                &mut block_buf,
                max_blocks_per_candidate,
                &mut total_blocks,
                max_total_blocks,
            );
            if score > best_score {
                best_score = score;
                best_el = Some(el);
                best_text = plain;
            }
        }
    }

    match best_el {
        Some(el) if !best_text.is_empty() => Some((el.inner_html(), best_text)),
        _ => None,
    }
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

#[must_use]
fn attr_pair_contains_ci(id: Option<&str>, class: Option<&str>, hint: &str) -> bool {
    id.is_some_and(|v| contains_ascii_ci(v, hint))
        || class.is_some_and(|v| contains_ascii_ci(v, hint))
}

#[must_use]
fn score_element_hints(el: ElementRef<'_>) -> i64 {
    let mut weight: i64 = match el.value().name() {
        "article" => 40,
        "main" => 30,
        "section" => 10,
        _ => 0,
    };

    let id = el.value().attr("id").filter(|s| !s.is_empty());
    let class = el.value().attr("class").filter(|s| !s.is_empty());
    if id.is_none() && class.is_none() {
        return weight;
    }

    for hint in NEGATIVE_HINTS {
        if attr_pair_contains_ci(id, class, hint) {
            weight -= 35;
        }
    }
    for hint in POSITIVE_HINTS {
        if attr_pair_contains_ci(id, class, hint) {
            weight += 20;
        }
    }
    weight
}

fn score_element(
    el: ElementRef<'_>,
    block_buf: &mut String,
    max_blocks_per_candidate: usize,
    total_blocks: &mut usize,
    max_total_blocks: usize,
) -> (i64, String) {
    let weight = score_element_hints(el);
    let mut plain = String::new();
    let mut text_score: i64 = 0;

    for (candidate_blocks, block) in el.select(&BLOCK_SELECTOR).enumerate() {
        if candidate_blocks >= max_blocks_per_candidate || *total_blocks >= max_total_blocks {
            break;
        }
        *total_blocks += 1;
        let mut text_iter = block.text();
        let Some(first) = text_iter.next() else {
            continue;
        };
        let trimmed = text_iter.next().map_or_else(
            || first.trim(),
            |second| {
                block_buf.clear();
                block_buf.push_str(first);
                block_buf.push_str(second);
                for segment in text_iter {
                    block_buf.push_str(segment);
                }
                block_buf.trim()
            },
        );

        if trimmed.len() < 20 {
            continue;
        }
        let words = trimmed.split_whitespace().count();
        #[allow(clippy::cast_possible_wrap)]
        {
            text_score += (words as i64).min(200);
        }
        if plain.is_empty() {
            plain.reserve(1024);
        } else {
            plain.push_str("\n\n");
        }
        plain.push_str(trimmed);
    }

    let total = weight + text_score;
    if total < 25 {
        return (0, String::new());
    }
    (total, plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_highest_scoring_container_and_extracts_paragraphs_with_reused_buffer() {
        let html = r#"<html><body>
            <div class="sidebar promo"><p>Subscribe to our newsletter for weekly updates and offers today.</p></div>
            <section class="intro"><p>Short overview paragraph with twenty plus characters here.</p></section>
            <article class="story prose">
                <p>First long paragraph detailing the architecture of fast readability passes in pure Rust.</p>
                <p>Second detailed paragraph verifying buffer reuse across multiple sibling paragraph elements.</p>
            </article>
        </body></html>"#;
        let doc = Html::parse_document(html);
        let (inner_html, plain) = pick_best_article_html(&doc).expect("article");
        assert!(inner_html.contains("First long paragraph"));
        assert!(inner_html.contains("Second detailed paragraph"));
        assert!(plain.contains("\n\nSecond detailed paragraph"));
        assert!(!plain.contains("Subscribe to our newsletter"));
    }

    #[test]
    fn matches_mixed_case_boilerplate_and_positive_hints_without_allocating() {
        let html = r#"<html><body>
            <div id="Site-Sidebar" class="PROMO-BANNER">
                <p>Promotional banner text that looks long enough to tempt a naive extractor without penalties.</p>
            </div>
            <div id="Main-Entry" class="Article-Prose">
                <p>Primary technical prose paragraph with clean explanation of zero-allocation filtering.</p>
            </div>
        </body></html>"#;
        let doc = Html::parse_document(html);
        let (inner_html, plain) = pick_best_article_html(&doc).expect("prose div");
        assert!(inner_html.contains("Primary technical prose"));
        assert!(!plain.contains("Promotional banner"));
    }

    #[test]
    fn enforces_candidate_and_block_node_count_bounds() {
        let mut html = String::from("<html><body><article>");
        for idx in 0..20 {
            html.push_str("<p>Paragraph number ");
            html.push_str(&idx.to_string());
            html.push_str(" with enough words to contribute to scoring cleanly.</p>");
        }
        html.push_str("</article></body></html>");
        let doc = Html::parse_document(&html);

        assert_eq!(pick_best_article_html_bounded(&doc, 0, 10, 100), None);
        let (_, plain) = pick_best_article_html_bounded(&doc, 5, 2, 10).expect("bounded article");
        assert!(plain.contains("Paragraph number 0"));
        assert!(plain.contains("Paragraph number 1"));
        assert!(!plain.contains("Paragraph number 2"));
    }
}
