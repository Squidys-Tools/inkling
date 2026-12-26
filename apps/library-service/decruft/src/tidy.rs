//! Leaves an article only with the markup that means something once the
//! page's own styles are gone: paragraphs, headings, lists, pictures, tables.

use std::cmp::Reverse;
use std::sync::LazyLock;

use ego_tree::{NodeId, NodeRef};
use regex::Regex;
use scraper::{ElementRef, Node};

use crate::code_blocks;
use crate::dom;
use crate::page::{self, Page, css, has, is_any, is_inside, parent, raw_text};
use crate::pictures;
use crate::standardize;

const HEADINGS: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6"];
/// Elements that only group others.
const WRAPPERS: &[&str] = &[
    "div", "section", "article", "main", "aside", "header", "footer", "nav", "content",
];
/// Elements that stay, whatever they hold.
const MEANINGFUL: &[&str] = &[
    "pre",
    "code",
    "table",
    "thead",
    "tbody",
    "tr",
    "td",
    "th",
    "ul",
    "ol",
    "li",
    "dl",
    "dt",
    "dd",
    "figure",
    "figcaption",
    "picture",
    "details",
    "summary",
    "blockquote",
    "form",
    "fieldset",
];
const INLINE: &[&str] = &[
    "a",
    "span",
    "strong",
    "em",
    "i",
    "b",
    "u",
    "code",
    "br",
    "small",
    "sub",
    "sup",
    "mark",
    "date",
    "del",
    "ins",
    "q",
    "abbr",
    "cite",
    "relative-time",
    "time",
    "font",
];
const MAY_BE_EMPTY: &[&str] = &[
    "area", "audio", "br", "circle", "col", "defs", "ellipse", "figure", "g", "hr", "iframe",
    "img", "input", "line", "mask", "param", "path", "pattern", "picture", "polygon", "polyline",
    "rect", "source", "stop", "svg", "td", "th", "track", "use", "video",
];

macro_rules! pattern {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new($pattern).expect("a valid pattern"));
    };
}

pattern!(PREFORMATTED, r"white-space\s*:\s*pre");
pattern!(SHOWN_AS_BLOCK, r"(?i)display\s*:\s*block");
pattern!(NUMBERED, r"^\d+\)");
pattern!(
    NAMED_AS_CONTENT,
    r"(?i)article|main|content|footnote|reference|bibliography"
);
pattern!(
    LINE_BREAKS,
    r"[\s\u{200b}\u{200e}\u{200f}\u{feff}&&[^\u{a0}\u{3000}]]+"
);
pattern!(INVISIBLE, r"[\u{200b}\u{200d}\u{200e}\u{200f}\u{feff}]+");
pattern!(SPACE_BEFORE_MARK, r" +([,.!?:;])");
pattern!(SPACE_BEFORE_STOP, r" +([,.])");

pub fn is_block(tag: &str) -> bool {
    WRAPPERS.contains(&tag)
        || HEADINGS.contains(&tag)
        || MEANINGFUL.contains(&tag) && !matches!(tag, "code" | "picture")
        || matches!(tag, "p" | "tfoot" | "address" | "hr")
}

pub fn tidy(page: &mut Page<'_>, title: Option<&str>) {
    join_drop_caps(page);
    drop_what_is_not_shown(page);
    demote_headings(page, title.unwrap_or_default());
    wrap_code(page);
    code_blocks::standardize_code_blocks(page.html, page.main);
    for pre in page.find("code > pre") {
        let outer = page.get(pre).and_then(parent).map(|outer| outer.id());
        if let Some(outer) = outer {
            page.replace(outer, pre);
        }
    }
    flatten_headings(page);
    pictures::tidy(page);
    name_paragraphs_and_lists(page);
    drop_note_copies(page);
    tidy_tables(page);
    show_players(page);
    name_blocks(page);
    unwrap_lone_cells(page);
    flatten(page);
    drop_permalinks(page);
    standardize::clean_attributes(page.html, page.main, false);
    unwrap_bare_spans(page);
    tidy_links(page);
    drop_empty(page);
    drop_trailing_headings(page);
    drop_dividers(page);
    flatten(page);
    drop_dividers(page);
    drop_line_breaks(page);
    tidy_spaces(page);
}

fn is_blank(element: ElementRef<'_>) -> bool {
    element.text().all(|text| text.trim().is_empty())
}

fn is_blank_text(node: NodeRef<'_, Node>) -> bool {
    node.value()
        .as_text()
        .is_some_and(|text| text.trim().is_empty())
}

fn is_formula(element: ElementRef<'_>) -> bool {
    element.value().name() == "math" || element.attr("data-latex").is_some()
}

fn is_in_drawing(element: ElementRef<'_>) -> bool {
    is_inside(element, &["svg"])
}

fn is_note_mark(element: ElementRef<'_>) -> bool {
    let id = element.attr("id").unwrap_or_default();
    element.value().name() == "sup" && id.starts_with("fnref:")
}

/// A large first letter and the capitals after it are one word:
/// `<span data-caps="initial">T</span><small>HE REST</small>`.
fn join_drop_caps(page: &mut Page<'_>) {
    for initial in page.find(r#"span[data-caps="initial"]"#) {
        let Some(element) = page.still(initial) else {
            continue;
        };
        let rest = page::next(element).filter(|next| is_any(*next, &["small"]));
        let rest = rest.map(|rest| rest.id());
        page.unwrap(initial);
        if let Some(rest) = rest {
            page.unwrap(rest);
        }
    }
}

fn drop_what_is_not_shown(page: &mut Page<'_>) {
    let Some(main) = page.main() else { return };
    let comments = main.descendants();
    let comments = comments.filter(|node| !node.value().is_element() && !node.value().is_text());
    let mut unseen: Vec<_> = comments.map(|node| node.id()).collect();
    unseen.extend(page.find("wbr"));
    for node in unseen {
        dom::remove_node(page.html, node);
    }
}

fn normalized(text: &str) -> String {
    let plain = text
        .replace(['\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}'], "'")
        .replace(['\u{2012}', '\u{2013}', '\u{2014}', '\u{2015}'], "-")
        .replace(['\u{201c}', '\u{201d}', '\u{201e}', '\u{201f}'], "\"")
        .replace('\u{2026}', "...");
    let words: Vec<_> = plain.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// The title is shown above the article, so that it holds no `h1` and does
/// not start with its title.
fn demote_headings(page: &mut Page<'_>, title: &str) {
    for heading in page.find("h1") {
        page.rename(heading, "h2");
    }
    let first = page.find("h2").into_iter().next();
    let Some(first) = first.and_then(|first| page.get(first)) else {
        return;
    };
    let text: String = first
        .text()
        .zip(first.descendants().filter(|node| node.value().is_text()))
        .filter(|(_, node)| {
            let around = node.ancestors().filter_map(ElementRef::wrap);
            !around
                .take_while(|element| element.id() != first.id())
                .any(is_permalink)
        })
        .map(|(text, _)| text)
        .collect();
    let title = normalized(title);
    if !title.is_empty() && normalized(&text) == title {
        let first = first.id();
        page.remove(first, "title");
    }
}

/// Code that keeps its line breaks is a block of code.
fn wrap_code(page: &mut Page<'_>) {
    for code in page.find("code") {
        let Some(element) = page.get(code) else {
            continue;
        };
        if is_inside(element, &["pre"]) {
            continue;
        }
        let style = element.attr("style").unwrap_or_default();
        let stands_alone = || {
            let alone =
                parent(element).is_some_and(|parent| page::text(parent) == page::text(element));
            alone && has(element, "br") && !is_inside(element, &["td", "th"])
        };
        if PREFORMATTED.is_match(style) || stands_alone() {
            page.wrap(code, "pre");
        }
    }
}

/// A link to the heading that it is in.
fn is_permalink(element: ElementRef<'_>) -> bool {
    if element.value().name() != "a" || parent(element).is_some_and(is_note_mark) {
        return false;
    }
    let holds = |name, words: &[&str]| {
        let value = element.attr(name).unwrap_or_default().to_lowercase();
        words.iter().any(|word| value.contains(word))
    };
    element.attr("href").unwrap_or_default().starts_with('#')
        || holds("title", &["permalink"])
        || holds("class", &["permalink", "heading-anchor", "anchor-link"])
        || matches!(
            page::text(element).as_str(),
            "#" | "¶" | "§" | "🔗" | "\u{feff}"
        )
}

fn drop_permalinks(page: &mut Page<'_>) {
    let links = page
        .find("h1 a, h2 a, h3 a, h4 a, h5 a, h6 a, a.permalink, a.anchor-link, a.heading-anchor");
    for link in links {
        if page.get(link).is_some_and(is_permalink) {
            dom::remove_node(page.html, link);
        }
    }
}

fn is_heading_tool(element: ElementRef<'_>) -> bool {
    let mut classes = element.value().classes();
    is_any(element, &["button"])
        || is_permalink(element)
        || classes.any(|class| matches!(class, "anchor" | "permalink-widget"))
        || is_any(element, &["span", "div"]) && element.select(css("a")).any(is_permalink)
}

/// Headings are words, formulas and marks of notes, without what is there to
/// share or link to them.
fn flatten_headings(page: &mut Page<'_>) {
    for heading in page.find("h1, h2, h3, h4, h5, h6") {
        let Some(element) = page.still(heading) else {
            continue;
        };
        let tools: Vec<_> = element
            .select(css("*"))
            .filter(|element| is_heading_tool(*element))
            .collect();
        let is_tool = |node: NodeRef<'_, Node>| {
            let mut around = node.ancestors();
            around.any(|above| tools.iter().any(|tool| tool.id() == above.id()))
        };
        let mut texts = element.descendants().filter(|node| node.value().is_text());
        let has_words = texts.any(|text| !is_blank_text(text) && !is_tool(text));
        let mut unwanted: Vec<_> = tools.iter().map(|tool| tool.id()).collect();
        if !has_words && !tools.is_empty() {
            // The whole title is a link to itself, or beside one.
            let links = tools[0].select(css("a")).filter(|link| is_permalink(*link));
            let links: Vec<_> = links.collect();
            let mut texts = tools[0].descendants().filter(|node| node.value().is_text());
            let is_beside = texts.any(|text| {
                let mut around = text.ancestors();
                !is_blank_text(text)
                    && !around.any(|above| links.iter().any(|link| link.id() == above.id()))
            });
            unwanted = Vec::new();
            if is_beside {
                unwanted.extend(links.iter().map(|link| link.id()));
            }
        }
        for tool in unwanted {
            dom::remove_node(page.html, tool);
        }
        let Some(element) = page.get(heading) else {
            continue;
        };
        let is_kept = |element: ElementRef<'_>| is_formula(element) || is_note_mark(element);
        let inner = element.select(css("*")).filter(|inner| {
            page::with_ancestors(*inner)
                .take_while(|above| above.id() != heading)
                .all(|above| !is_kept(above))
        });
        let inner: Vec<_> = inner
            .map(|inner| (inner.id(), inner.value().name() == "br"))
            .collect();
        for (inner, is_break) in inner {
            if is_break {
                page.insert_text_before(inner, " ");
            }
            page.unwrap(inner);
        }
        page.join_texts(heading);
        let ends = page.get(heading).map(|element| {
            let id = |node: Option<NodeRef<'_, Node>>| node.map(|node| node.id());
            (id(element.first_child()), id(element.last_child()))
        });
        if let Some((first, last)) = ends {
            page.change_text(first, |text| text.trim_start().to_string());
            page.change_text(last, |text| text.trim_end().to_string());
        }
    }
}

fn name_paragraphs_and_lists(page: &mut Page<'_>) {
    for paragraph in page.find(r#"div[data-testid^="paragraph"], div[role="paragraph"]"#) {
        page.rename(paragraph, "p");
    }
    for list in page.find(r#"div[role="list"]"#) {
        let Some(element) = page.get(list) else {
            continue;
        };
        let label = element.select(css(r#"div[role="listitem"] .label"#)).next();
        let is_numbered = label.is_some_and(|label| NUMBERED.is_match(&page::text(label)));
        let items = element.child_elements();
        let items = items.filter(|item| item.attr("role") == Some("listitem"));
        let items: Vec<_> = items
            .map(|item| {
                let content = item.select(css(".content")).next();
                (item.id(), content.map(|content| content.id()))
            })
            .collect();
        for (item, content) in items {
            page.rename(item, "li");
            if let Some(content) = content {
                page.set_children(item, &[content]);
                page.unwrap(content);
            }
        }
        page.rename(list, if is_numbered { "ol" } else { "ul" });
    }
}

/// Papers from LaTeX hold a second copy of each note, and number what they
/// refer to in links that lead nowhere here.
fn drop_note_copies(page: &mut Page<'_>) {
    for copy in page.find("span.ltx_note_outer") {
        dom::remove_node(page.html, copy);
    }
    for reference in page.find("a.ltx_ref") {
        if page
            .get(reference)
            .is_some_and(|link| has(link, "span.ltx_ref_tag"))
        {
            page.unwrap(reference);
        }
    }
}

/// The rows and cells that are a table's own, and not of a table inside of it.
fn own_cells(table: ElementRef<'_>) -> Vec<Vec<ElementRef<'_>>> {
    let is_own = |element: &ElementRef<'_>| {
        let mut around = page::with_ancestors(*element).skip(1);
        around
            .find(|above| above.value().name() == "table")
            .is_some_and(|above| above.id() == table.id())
    };
    let rows = table.select(css("tr")).filter(is_own);
    rows.map(|row| {
        let cells = row.child_elements();
        cells.filter(|cell| is_any(*cell, &["td", "th"])).collect()
    })
    .collect()
}

/// A table of one column only places what it holds.
fn tidy_tables(page: &mut Page<'_>) {
    const MEDIA: &str = "img, picture, video, audio, iframe, svg, math, [data-latex]";
    for table in page.find("table") {
        let Some(element) = page.still(table) else {
            continue;
        };
        if is_blank(element) && !has(element, MEDIA) {
            dom::remove_node(page.html, table);
            continue;
        }
        let rows = own_cells(element);
        let mut cells = rows.iter().flatten();
        let is_data =
            rows.iter().any(|row| row.len() > 1) || cells.any(|cell| cell.value().name() == "th");
        if rows.is_empty() || is_data {
            continue;
        }
        let cells: Vec<_> = rows.iter().flatten().map(|cell| cell.id()).collect();
        for cell in &cells {
            page.rename(*cell, "div");
        }
        page.set_children(table, &cells);
        page.unwrap(table);
    }
}

fn show_players(page: &mut Page<'_>) {
    for video in page.find("video:not([controls])") {
        dom::set_attr(page.html, video, "controls", "");
    }
    for player in page.find("lite-youtube[videoid]") {
        let Some(element) = page.get(player) else {
            continue;
        };
        let title = element.attr("videotitle").unwrap_or("YouTube video player");
        let title = title.to_string();
        let id = element.attr("videoid").unwrap_or_default();
        let source = format!("https://www.youtube.com/embed/{id}");
        let frame = page.create("iframe");
        dom::set_attr(page.html, frame, "src", &source);
        dom::set_attr(page.html, frame, "title", &title);
        dom::set_attr(page.html, frame, "allowfullscreen", "");
        page.replace(player, frame);
    }
}

/// Gives elements that are styled as paragraphs and blocks the name of one.
fn name_blocks(page: &mut Page<'_>) {
    let Some(main) = page.main() else { return };
    let named = main.select(css("*")).filter_map(|element| {
        let tag = element.value().name();
        if tag.contains('-') {
            let is_own = !INLINE.contains(&tag) && !is_in_drawing(element);
            return is_own.then_some((element.id(), "div"));
        }
        if tag != "span" {
            return None;
        }
        let meant = element.attr("data-as").unwrap_or_default().to_lowercase();
        let meant = HEADINGS
            .iter()
            .chain(&["p", "li", "blockquote"])
            .find(|tag| **tag == meant);
        if let Some(tag) = meant {
            return Some((element.id(), *tag));
        }
        let is_block = element.value().classes().any(|class| class == "block")
            || SHOWN_AS_BLOCK.is_match(element.attr("style").unwrap_or_default());
        (is_block && !is_blank(element)).then_some((element.id(), "p"))
    });
    let named: Vec<_> = named.collect();
    for (element, tag) in named {
        page.rename(element, tag);
    }
}

/// Once its clutter is gone, a table that places things can have one block of
/// content left.
fn unwrap_lone_cells(page: &mut Page<'_>) {
    for table in page.find("table") {
        let Some(element) = page.still(table) else {
            continue;
        };
        if has(element, "thead, tfoot, th, caption") {
            continue;
        }
        let rows = own_cells(element);
        let mut filled = rows.iter().flatten().filter(|cell| !is_blank(**cell));
        let (Some(cell), None) = (filled.next(), filled.next()) else {
            continue;
        };
        let mut children = cell.child_elements().filter(|child| !is_blank(*child));
        let (Some(child), None) = (children.next(), children.next()) else {
            continue;
        };
        let child = is_block(child.value().name()).then(|| child.id());
        drop(children);
        if let Some(child) = child {
            page.replace(table, child);
        }
    }
}

fn is_named_as_content(element: ElementRef<'_>) -> bool {
    NAMED_AS_CONTENT.is_match(element.attr("class").unwrap_or_default())
}

fn is_kept_wrapper(element: ElementRef<'_>) -> bool {
    const ROLES: &[&str] = &["article", "main", "navigation", "banner", "contentinfo"];
    is_formula(element)
        || page::with_ancestors(element).any(|above| above.attr("data-callout").is_some())
        || element
            .attr("role")
            .is_some_and(|role| ROLES.contains(&role))
        || is_named_as_content(element)
        || element.child_elements().any(|child| {
            is_any(child, MEANINGFUL)
                || child.attr("role") == Some("article")
                || is_named_as_content(child)
        })
}

fn has_inline_content(element: ElementRef<'_>) -> bool {
    element.children().any(|child| {
        let is_text = child.value().is_text() && !is_blank_text(child);
        is_text || ElementRef::wrap(child).is_some_and(|child| is_any(child, INLINE))
    })
}

fn is_only_inline(element: ElementRef<'_>) -> bool {
    element.children().all(|child| {
        child.value().is_text()
            || ElementRef::wrap(child).is_some_and(|child| is_any(child, INLINE))
    })
}

/// Whether a link around whole blocks is in here, which no paragraph can hold.
fn holds_block(element: ElementRef<'_>) -> bool {
    let mut inner = element.descendants().skip(1).filter_map(ElementRef::wrap);
    inner.any(|inner| is_block(inner.value().name()))
}

/// Takes a wrapper away, or makes it the paragraph that it is. Whether there
/// was something to do.
fn flatten_one(page: &mut Page<'_>, wrapper: NodeId) -> bool {
    let Some(element) = page.still(wrapper) else {
        return false;
    };
    if is_kept_wrapper(element) {
        return false;
    }
    let is_top = parent(element).is_some_and(|parent| parent.id() == page.main);
    if element.child_elements().next().is_none() && is_blank(element) {
        dom::remove_node(page.html, wrapper);
    } else if !has_inline_content(element) {
        page.unwrap(wrapper);
    } else if is_only_inline(element) && !is_blank(element) && !holds_block(element) {
        page.rename(wrapper, "p");
    } else if is_top
        && element.child_elements().next().is_some()
        && !element.child_elements().any(|child| is_any(child, INLINE))
    {
        page.unwrap(wrapper);
    } else {
        return false;
    }
    true
}

fn flatten(page: &mut Page<'_>) {
    const ALL: &str = "div, section, article, main, aside, header, footer, nav, content";
    loop {
        let mut is_changed = false;
        let Some(main) = page.main() else { return };
        let tops = main.child_elements().filter(|top| is_any(*top, WRAPPERS));
        let tops: Vec<_> = tops.map(|top| top.id()).collect();
        for top in tops {
            is_changed |= flatten_one(page, top);
        }
        let depth = |node: &NodeId| {
            let element = page.get(*node).into_iter();
            Reverse(element.flat_map(page::with_ancestors).count())
        };
        let mut wrappers = page.find(ALL);
        wrappers.sort_by_cached_key(depth);
        for wrapper in wrappers {
            is_changed |= flatten_one(page, wrapper);
        }
        for wrapper in page.find(ALL) {
            let Some(element) = page.still(wrapper) else {
                continue;
            };
            let children: Vec<_> = element.child_elements().collect();
            let is_paragraphs =
                !children.is_empty() && children.iter().all(|child| is_any(*child, &["p"]));
            if (is_paragraphs || !is_kept_wrapper(element)) && !has_inline_content(element) {
                page.unwrap(wrapper);
                is_changed = true;
            }
        }
        if !is_changed {
            return;
        }
    }
}

fn unwrap_bare_spans(page: &mut Page<'_>) {
    for span in page.find("span") {
        let attributes = page.get(span).map(|span| span.value().attrs().count());
        if attributes == Some(0) {
            page.unwrap(span);
        }
    }
    page.join_texts(page.main);
}

fn tidy_links(page: &mut Page<'_>) {
    for link in page.find("code a, a:not([href]):not([id]):not([name])") {
        page.unwrap(link);
    }
    for link in page.find("a[href]") {
        let Some(element) = page.get(link) else {
            continue;
        };
        let href = element.attr("href").unwrap_or_default().to_string();
        if href.starts_with('#') {
            if has(element, "h1, h2, h3, h4, h5, h6") {
                page.unwrap(link);
            }
            continue;
        }
        // A card's link goes on its heading, so that no link holds a block.
        let heading = element
            .child_elements()
            .find(|child| is_any(*child, HEADINGS))
            .map(|heading| heading.id());
        let Some(heading) = heading else {
            continue;
        };
        if !href.is_empty() {
            let inner = page.create("a");
            dom::set_attr(page.html, inner, "href", &href);
            page.take_children(inner, heading);
            page.set_children(heading, &[inner]);
            page.unwrap(link);
        }
    }
}

fn is_empty(element: ElementRef<'_>) -> bool {
    if is_any(element, MAY_BE_EMPTY)
        || is_formula(element)
        || parent(element).is_some_and(|parent| is_inside(parent, &["math"]))
    {
        return false;
    }
    let mut children = element.child_elements().peekable();
    // What is left of a list of tags once its links are gone.
    let is_commas = element.value().name() == "div"
        && children.peek().is_some()
        && children.all(|child| {
            is_any(child, &["span"]) && matches!(page::text(child).as_str(), "" | ",")
        });
    let is_nothing = |node: NodeRef<'_, Node>| {
        let is_break = node
            .value()
            .as_element()
            .is_some_and(|it| it.name() == "br");
        is_break || is_blank_text(node)
    };
    is_commas || element.children().all(is_nothing)
}

fn drop_empty(page: &mut Page<'_>) {
    for element in page.find("*").into_iter().rev() {
        if page.get(element).is_some_and(is_empty) {
            // Words on both sides of a space in an element stay apart.
            let is_space = page.get(element).is_some_and(|element| {
                is_any(element, INLINE) && element.children().next().is_some()
            });
            if is_space {
                page.insert_text_before(element, " ");
            }
            dom::remove_node(page.html, element);
        }
    }
}

/// A heading that nothing follows was one for clutter.
fn drop_trailing_headings(page: &mut Page<'_>) {
    const MEDIA: &str = "img, picture, video, audio, iframe, [data-latex]";
    for heading in page.find("h1, h2, h3, h4, h5, h6").into_iter().rev() {
        let Some(element) = page.get(heading) else {
            continue;
        };
        let inside = page::with_ancestors(element).take_while(|above| above.id() != page.main);
        let mut after = inside.flat_map(|above| above.next_siblings());
        let is_followed = after.any(|node| match ElementRef::wrap(node) {
            Some(element) => {
                !is_blank(element)
                    || is_any(element, &["img", "picture", "video", "audio", "iframe"])
                    || has(element, MEDIA)
            }
            None => node.value().is_text() && !is_blank_text(node),
        });
        drop(after);
        if is_followed {
            return;
        }
        page.remove(heading, "heading without content");
    }
}

fn beside(node: NodeRef<'_, Node>, is_after: bool) -> Option<NodeRef<'_, Node>> {
    if is_after {
        node.next_siblings().find(|node| !is_blank_text(*node))
    } else {
        node.prev_siblings().find(|node| !is_blank_text(*node))
    }
}

fn is_tag(node: NodeRef<'_, Node>, is_one: impl Fn(&str) -> bool) -> bool {
    node.value()
        .as_element()
        .is_some_and(|it| is_one(it.name()))
}

fn drop_dividers(page: &mut Page<'_>) {
    for divider in page.find("hr") {
        let Some(element) = page.get(divider) else {
            continue;
        };
        let is_top = parent(element).is_some_and(|parent| parent.id() == page.main);
        let is_lone = match beside(*element, false) {
            Some(before) => is_tag(before, |tag| tag == "hr"),
            None => is_top,
        };
        if is_lone {
            dom::remove_node(page.html, divider);
        }
    }
    let last = page.main().and_then(|main| {
        let mut children = main.children().rev();
        let last = children.find(|node| !is_blank_text(*node))?;
        is_tag(last, |tag| tag == "hr").then(|| last.id())
    });
    if let Some(last) = last {
        dom::remove_node(page.html, last);
    }
}

/// Blocks stand apart without line breaks, and text without more than two.
fn drop_line_breaks(page: &mut Page<'_>) {
    let is_break = |node: NodeRef<'_, Node>| is_tag(node, |tag| tag == "br");
    let is_block = |node: NodeRef<'_, Node>| is_tag(node, is_block);
    let mut unwanted = Vec::new();
    for first in page.find("br") {
        let Some(element) = page.get(first) else {
            continue;
        };
        let before = beside(*element, false);
        if before.is_some_and(is_break) {
            continue;
        }
        let group = std::iter::successors(Some(*element), |node| {
            beside(*node, true).filter(|next| is_break(*next))
        });
        let group: Vec<_> = group.collect();
        let after = group.last().and_then(|last| beside(*last, true));
        let is_in_code = is_inside(element, &["pre", "code"]);
        let is_in_block =
            parent(element).is_some_and(|parent| parent.id() == page.main || is_block(*parent));
        let is_between = before.is_some_and(is_block) && after.is_some_and(is_block);
        let is_at_end = before.is_none() || after.is_none();
        let kept = if is_in_block && !is_in_code && (is_between || is_at_end) {
            0
        } else {
            2
        };
        unwanted.extend(group.iter().skip(kept).map(|node| node.id()));
    }
    for unwanted in unwanted {
        dom::remove_node(page.html, unwanted);
    }
}

fn is_language_with_spaced_marks(page: &Page<'_>) -> bool {
    let root = page.html.root_element();
    let language = root.attr("lang").unwrap_or_default().trim().to_lowercase();
    language == "fr" || language.starts_with("fr-") || language.starts_with("fr_")
}

/// Elements that belong to the word before them, as in H<sub>2</sub>O.
fn is_tight(node: NodeRef<'_, Node>) -> bool {
    ElementRef::wrap(node)
        .is_some_and(|element| is_any(element, &["sub", "sup", "code"]) && !is_note_mark(element))
}

fn node_text(node: NodeRef<'_, Node>) -> String {
    match ElementRef::wrap(node) {
        Some(element) => raw_text(element),
        None => node
            .value()
            .as_text()
            .map(|text| text.to_string())
            .unwrap_or_default(),
    }
}

/// Whether two neighbours stand apart on the page with nothing in the markup
/// that says so.
fn need_space(one: NodeRef<'_, Node>, other: NodeRef<'_, Node>) -> bool {
    if !one.value().is_element() && !other.value().is_element() {
        return false;
    }
    if is_tight(one) || is_tight(other) || ElementRef::wrap(other).is_some_and(is_note_mark) {
        return false;
    }
    let (before, after) = (node_text(one), node_text(other));
    let is_spaced = one.value().is_text() && before.ends_with(char::is_whitespace)
        || other.value().is_text() && after.starts_with(char::is_whitespace);
    let closes = |mark: char| ",.!?:;)]”’'—–".contains(mark);
    let opens = |mark: char| ",.!?:;([“‘'—–".contains(mark);
    !is_spaced && !after.starts_with(closes) && !before.trim_end().ends_with(opens)
}

fn tidy_spaces(page: &mut Page<'_>) {
    let marks: &Regex = if is_language_with_spaced_marks(page) {
        &SPACE_BEFORE_STOP
    } else {
        &SPACE_BEFORE_MARK
    };
    let Some(main) = page.main() else { return };
    let is_plain = |node: NodeRef<'_, Node>| {
        let mut around = node.ancestors().filter_map(ElementRef::wrap);
        !around.any(|above| is_any(above, &["pre", "code", "svg"]))
    };
    let texts = main.descendants().filter(|node| node.value().is_text());
    let texts: Vec<_> = texts
        .filter(|text| is_plain(*text))
        .map(|text| text.id())
        .collect();
    for text in texts {
        page.change_text(Some(text), |text| {
            let text = INVISIBLE.replace_all(text, "");
            let text = LINE_BREAKS.replace_all(&text, " ");
            let text = text.replace('\u{a0}', " ");
            marks.replace_all(&text, "$1").into_owned()
        });
    }
    move_spaces_out(page);

    let Some(main) = page.main() else { return };
    let elements = main.descendants().filter(|node| node.value().is_element());
    let elements = elements.filter(|element| {
        is_plain(*element) && !is_tag(*element, |tag| matches!(tag, "pre" | "code" | "svg"))
    });
    let mut apart = Vec::new();
    for element in elements {
        let mut children = element.children().peekable();
        while let Some(child) = children.next() {
            if let Some(next) = children.peek()
                && need_space(child, *next)
            {
                apart.push(next.id());
            }
        }
    }
    for next in apart {
        page.insert_text_before(next, " ");
    }
    page.join_texts(page.main);
}

/// `<b>word </b>next` is `<b>word</b> next`.
fn move_spaces_out(page: &mut Page<'_>) {
    for inline in page.find("*").into_iter().rev() {
        let Some(element) = page.get(inline).filter(|element| {
            is_any(*element, INLINE) && !is_inside(*element, &["pre", "code", "svg"])
        }) else {
            continue;
        };
        let end = |node: Option<NodeRef<'_, Node>>, is_spaced: fn(&str) -> bool| {
            let node = node?;
            let text = node.value().as_text()?;
            is_spaced(text).then(|| node.id())
        };
        let first = end(element.first_child(), |text| text.starts_with(' '));
        if first.is_some() {
            page.change_text(first, |text| text.trim_start_matches(' ').to_string());
            page.insert_text_before(inline, " ");
        }
        let Some(element) = page.get(inline) else {
            continue;
        };
        let last = end(element.last_child(), |text| text.ends_with(' '));
        if last.is_some() {
            page.change_text(last, |text| text.trim_end_matches(' ').to_string());
            page.insert_text_after(inline, " ");
        }
    }
    page.join_texts(page.main);
    let Some(main) = page.main() else { return };
    let doubled = main.descendants().filter(|node| {
        let is_doubled = |text: &str| text.contains("  ");
        node.value().as_text().is_some_and(|text| is_doubled(text))
    });
    let is_plain = |node: &NodeRef<'_, Node>| {
        let mut around = node.ancestors().filter_map(ElementRef::wrap);
        !around.any(|above| is_any(above, &["pre", "code", "svg"]))
    };
    let doubled: Vec<_> = doubled.filter(is_plain).map(|node| node.id()).collect();
    for text in doubled {
        page.change_text(Some(text), |text| {
            LINE_BREAKS.replace_all(text, " ").into_owned()
        });
    }
}

#[cfg(test)]
mod tests {
    use scraper::Html;

    use super::*;

    fn tidied(html: &str) -> String {
        let mut html = Html::parse_document(html);
        let main = html.select(css("body")).next().map(|body| body.id());
        let main = main.expect("a page has a body");
        let mut page = Page {
            html: &mut html,
            main,
            removals: None,
        };
        tidy(&mut page, Some("The Ink"));
        dom::inner_html(&html, main)
    }

    #[test]
    fn only_markup_with_a_meaning_is_left() {
        for (given, expected) in [
            (
                "<div class=a><section><p>One</p></section></div>",
                "<p>One</p>",
            ),
            (
                "<div>One <b>two</b></div><p>x</p>",
                "<p>One <b>two</b></p><p>x</p>",
            ),
            (
                "<h1 id=a>The Ink</h1><h1>How</h1><p>x</p>",
                "<h2>How</h2><p>x</p>",
            ),
            (
                r##"<h2><a href="/how">How</a> <a href="#how">#</a></h2><p>x</p>"##,
                "<h2>How</h2><p>x</p>",
            ),
            (
                r##"<h2><a href="#how">How</a></h2><p>x</p>"##,
                "<h2>How</h2><p>x</p>",
            ),
            ("<p>x</p><h3>Share this</h3><hr>", "<p>x</p>"),
            ("<p>x</p><br><br><p>y<br></p>", "<p>x</p><p>y</p>"),
            (
                "<table><tr><td><p>x</p></td></tr></table><p>y</p>",
                "<p>x</p><p>y</p>",
            ),
            (
                r#"<a href="/x"><h3>Pen</h3><p>x</p></a>"#,
                r#"<h3><a href="/x">Pen</a></h3><p>x</p>"#,
            ),
            (
                r#"<p><span style="display:block">x</span></p>"#,
                "<p><p>x</p></p>",
            ),
            ("<code>a<br>b</code>", "<pre><code>a\nb</code></pre>"),
        ] {
            let tidied = tidied(given).replace("> <", "><");
            assert_eq!(tidied.trim(), expected, "{given}");
        }
    }

    #[test]
    fn a_list_keeps_its_numbers() {
        let list = r#"<ol start="5" reversed=""><li value="9">x</li></ol>"#;
        assert_eq!(tidied(list), list);
    }

    #[test]
    fn text_in_a_block_beside_another_block_stays() {
        let tidied = tidied("<div>Words first<blockquote>Then a quote</blockquote></div>");
        assert!(tidied.contains("Words first"), "{tidied}");
        assert!(tidied.contains("Then a quote"), "{tidied}");
    }

    #[test]
    fn spaces_stand_between_words_and_not_inside_of_them() {
        for (given, expected) in [
            ("<p>One<b> two </b>three</p>", "<p>One <b>two</b> three</p>"),
            (
                "<p>H<sub>2</sub>O , \n  dry</p>",
                "<p>H<sub>2</sub>O, dry</p>",
            ),
            (
                "<table><tr><th>A</th><th>B</th></tr></table>",
                "<table> <tbody><tr><th>A</th> <th>B</th></tr></tbody></table>",
            ),
            (
                "<pre><code>a  b</code></pre>",
                "<pre><code>a  b</code></pre>",
            ),
        ] {
            let words = |html: &str| {
                let html = Html::parse_fragment(html);
                raw_text(html.root_element()).trim().to_string()
            };
            assert_eq!(words(&tidied(given)), words(expected), "{given}");
        }
        let french = tidied("<html lang=fr-CA><p>Vraiment ? Oui , non</p>");
        assert_eq!(french, "<p>Vraiment ? Oui, non</p>");
    }
}
