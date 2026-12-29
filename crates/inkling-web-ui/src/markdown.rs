//! CommonMark + GFM Markdown renderer powered by `pulldown-cmark` and sanitized with `ammonia`,
//! automatically wrapping wide tables in horizontally scrollable `.ink-table-wrap` containers.

use maud::{Markup, PreEscaped};
use pulldown_cmark::{Options, Parser, html};

/// Converts Markdown text into safe, sanitized HTML wrapped cleanly for editorial prose.
#[must_use]
pub fn render_markdown(source: &str) -> Markup {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TASKLISTS);
    opts.insert(Options::ENABLE_HEADING_ATTRIBUTES);

    let parser = Parser::new_ext(source, opts);
    let mut raw_html = String::with_capacity(source.len().saturating_mul(2));
    html::push_html(&mut raw_html, parser);

    let mut clean = ammonia::Builder::default()
        .add_generic_attributes(["id", "class"])
        .clean(&raw_html)
        .to_string();

    // Wrap tables so wide legal/CCPA matrices scroll cleanly on narrow screens instead of clipping.
    clean = clean
        .replace("<table>", "<div class=\"ink-table-wrap\"><table>")
        .replace("</table>", "</table></div>");

    PreEscaped(clean)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_tables_with_scroll_wrapper_and_strips_scripts() {
        let md = "| A | B |\n|---|---|\n| 1 | 2 |\n\n<script>alert(1)</script>";
        let html = render_markdown(md).into_string();
        assert!(html.contains("<div class=\"ink-table-wrap\"><table>"));
        assert!(!html.contains("<script>"));
    }
}
