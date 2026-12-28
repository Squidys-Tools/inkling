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

/// Selects the highest-scoring readable HTML container from a parsed document.
#[must_use]
pub fn pick_best_article_html(doc: &Html) -> Option<(String, String)> {
    let mut best_score = 0_i64;
    let mut best_html = None;
    let mut best_text = None;

    for sel in &*CANDIDATE_SELECTORS {
        for el in doc.select(sel) {
            let (score, plain) = score_element(el);
            if score > best_score {
                best_score = score;
                best_html = Some(el.inner_html());
                best_text = Some(plain);
            }
        }
    }

    match (best_html, best_text) {
        (Some(html), Some(text)) if !text.is_empty() => Some((html, text)),
        _ => None,
    }
}

fn score_element(el: ElementRef<'_>) -> (i64, String) {
    let mut weight: i64 = match el.value().name() {
        "article" => 40,
        "main" => 30,
        "section" => 10,
        _ => 0,
    };

    let class_and_id = format!(
        "{} {}",
        el.value().attr("id").unwrap_or_default(),
        el.value().attr("class").unwrap_or_default()
    )
    .to_ascii_lowercase();

    for hint in NEGATIVE_HINTS {
        if class_and_id.contains(hint) {
            weight -= 35;
        }
    }
    for hint in POSITIVE_HINTS {
        if class_and_id.contains(hint) {
            weight += 20;
        }
    }

    let mut plain = String::new();
    let mut text_score: i64 = 0;

    for block in el.select(&BLOCK_SELECTOR) {
        let block_text: String = block.text().collect();
        let trimmed = block_text.trim();
        if trimmed.len() < 20 {
            continue;
        }
        let words = trimmed.split_whitespace().count();
        #[allow(clippy::cast_possible_wrap)]
        {
            text_score += (words as i64).min(200);
        }
        if !plain.is_empty() {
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
