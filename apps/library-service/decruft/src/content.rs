use std::collections::HashMap;

use ego_tree::NodeId;
use scraper::Html;

use crate::dom;
use crate::scorer;

/// Entry-point selectors in priority order, from most specific
/// content containers to the generic `body`, which always matches.
const ENTRY_POINT_SELECTORS: &[&str] = &[
    "#post",
    ".post-content",
    ".post-body",
    ".article-content",
    "#article-content",
    ".js-article-content",
    ".article_post",
    ".article-wrapper",
    ".entry-content",
    ".content-article",
    ".instapaper_body",
    ".post",
    ".markdown-body",
    "article",
    "[role=\"article\"]",
    "main",
    "[role=\"main\"]",
    ".article-body",
    "#content",
    "body",
];

const MIN_WORDS_FOR_CHILD_PREFERENCE: usize = 50;
const MIN_CELL_SCORE: f64 = 50.0;

struct Candidate {
    node_id: NodeId,
    score: f64,
    selector_index: usize,
}

/// Find the main content element in the document.
/// Returns the `NodeId` of the best content container.
#[must_use]
pub fn find_main_content(html: &Html) -> NodeId {
    let candidates = collect_candidates(html);
    if let [only] = &candidates[..]
        && dom::is_tag(html, only.node_id, "body")
        && let Some(cell) = find_table_based_content(html, only.node_id)
    {
        return cell;
    }
    pick_best(html, &candidates).unwrap_or_else(|| html.tree.root().id())
}

/// Every element an entry-point selector matches, best first.
fn collect_candidates(html: &Html) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    let mut scores: HashMap<NodeId, f64> = HashMap::new();
    for (selector_index, selector) in ENTRY_POINT_SELECTORS.iter().enumerate() {
        for node_id in dom::select_ids(html, selector) {
            #[expect(clippy::cast_precision_loss)]
            let priority = (ENTRY_POINT_SELECTORS.len() - selector_index) as f64 * 40.0;
            let own = *scores
                .entry(node_id)
                .or_insert_with(|| scorer::score_element(html, node_id));
            candidates.push(Candidate {
                node_id,
                score: priority + own,
                selector_index,
            });
        }
    }
    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
    candidates
}

/// The top candidate, or the one inside it that a more specific selector
/// matched and that has real content. Several of those side by side mean a
/// listing, whose container is the content.
fn pick_best(html: &Html, candidates: &[Candidate]) -> Option<NodeId> {
    let top = candidates.first()?;
    let mut best = top;
    for child in &candidates[1..] {
        if child.selector_index >= best.selector_index
            || !is_within(html, child.node_id, best.node_id)
            || dom::count_words(&dom::text_content(html, child.node_id))
                <= MIN_WORDS_FOR_CHILD_PREFERENCE
        {
            continue;
        }
        let alike = candidates.iter().filter(|other| {
            other.selector_index == child.selector_index
                && is_within(html, other.node_id, top.node_id)
        });
        if alike.count() == 1 {
            best = child;
        }
    }
    Some(best.node_id)
}

fn is_within(html: &Html, node_id: NodeId, container: NodeId) -> bool {
    node_id == container || dom::is_ancestor(html, node_id, container)
}

/// The cell that holds the content of a page laid out with tables. When most
/// of the text is outside of it, the tables are only part of the page.
fn find_table_based_content(html: &Html, body: NodeId) -> Option<NodeId> {
    let tables = dom::select_ids(html, "table");
    if !tables.iter().any(|&table| is_layout_table(html, table)) {
        return None;
    }
    let mut best: Option<(NodeId, f64)> = None;
    for cell in dom::select_ids(html, "td") {
        let score = scorer::score_element(html, cell);
        if score > best.map_or(0.0, |(_, best)| best) {
            best = Some((cell, score));
        }
    }
    let (cell, _) = best.filter(|(_, score)| *score > MIN_CELL_SCORE)?;
    let words = |node_id| dom::count_words(&dom::text_content(html, node_id));
    (words(cell) * 2 >= words(body)).then_some(cell)
}

fn is_layout_table(html: &Html, table: NodeId) -> bool {
    if scorer::is_content_table(html, table) {
        return true;
    }
    // Several columns, with a width given to one of them.
    dom::descendant_elements_by_tag(html, table, "tr")
        .into_iter()
        .any(|row| {
            let mut cells = dom::child_elements(html, row);
            cells.retain(|&cell| dom::is_tag(html, cell, "td"));
            let is_sized = |&cell: &NodeId| {
                dom::get_attr(html, cell, "width").is_some_and(|width| !width.is_empty())
            };
            cells.len() >= 2 && cells.iter().any(is_sized)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_main_content_picks_article_over_nav() {
        let words = "word ".repeat(120);
        let html_str = format!(
            r#"<html><body>
            <nav><a href="/">Home</a><a href="/about">About</a></nav>
            <article><p>{words}</p></article>
            </body></html>"#
        );
        let doc = Html::parse_document(&html_str);
        let main = find_main_content(&doc);
        let tag = dom::tag_name(&doc, main);
        assert_eq!(tag.as_deref(), Some("article"));
    }

    #[test]
    fn find_main_content_picks_post_content_over_body() {
        let words = "word ".repeat(120);
        let html_str = format!(
            r#"<html><body>
            <div class="post-content"><p>{words}</p></div>
            </body></html>"#
        );
        let doc = Html::parse_document(&html_str);
        let main = find_main_content(&doc);
        let class = dom::get_attr(&doc, main, "class");
        assert_eq!(class.as_deref(), Some("post-content"));
    }

    fn chosen(html: &str) -> Option<String> {
        let html = Html::parse_document(html);
        let main = find_main_content(&html);
        dom::get_attr(&html, main, "id").or_else(|| dom::tag_name(&html, main))
    }

    #[test]
    fn a_page_with_no_marked_content_is_read_whole() {
        let words = "word ".repeat(200);
        let html = format!("<div id=a><p>{words}</p></div><div id=b><p>{words}{words}</p></div>");
        assert_eq!(chosen(&html).as_deref(), Some("body"));
    }

    #[test]
    fn a_list_of_articles_is_kept_whole() {
        let words = "word ".repeat(200);
        let one = format!("<main id=list><article id=a><p>{words}</p></article></main>");
        assert_eq!(chosen(&one).as_deref(), Some("a"));
        let two = one.replace(
            "</main>",
            &format!("<article><p>{words}</p></article></main>"),
        );
        assert_eq!(chosen(&two).as_deref(), Some("list"));
    }

    #[test]
    fn a_table_that_lays_a_page_out_gives_up_its_main_cell() {
        let words = "word ".repeat(120);
        let page = |outside: &str| {
            format!(
                "<table width=700><tr><td>Menu</td><td id=story><p>{words}</p></td></tr></table>{outside}"
            )
        };
        assert_eq!(chosen(&page("")).as_deref(), Some("story"));
        let most_is_outside = format!("<p>{words}{words}</p>");
        assert_eq!(chosen(&page(&most_is_outside)).as_deref(), Some("body"));
    }
}
