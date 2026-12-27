use crate::model::ParsedBookmark;
use inkling_core::parse_safe_http_url;
use scraper::{Html, Selector};

/// Parses Netscape Bookmark File Format HTML (Chrome, Firefox, Safari, Arc, Brave, Pocket HTML).
#[must_use]
pub fn parse_netscape_html(html: &str) -> Vec<ParsedBookmark> {
    let doc = Html::parse_document(html);
    let Ok(sel) = Selector::parse("a[href]") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for el in doc.select(&sel) {
        let Some(href) = el.value().attr("href") else {
            continue;
        };
        let Ok(url) = parse_safe_http_url(href) else {
            continue;
        };
        let title_raw: String = el.text().collect();
        let title = clean_opt(&title_raw);
        let saved_at_ms = el
            .value()
            .attr("add_date")
            .and_then(|v| v.trim().parse::<i64>().ok())
            .map(|secs| {
                if secs > 1_000_000_000_000 {
                    secs
                } else {
                    secs.saturating_mul(1_000)
                }
            });
        let tags = el.value().attr("tags").map_or_default(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        });

        out.push(ParsedBookmark {
            url: url.into(),
            title,
            saved_at_ms,
            tags,
            folder: Vec::new(),
            note: None,
        });
    }
    out
}

fn clean_opt(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}
