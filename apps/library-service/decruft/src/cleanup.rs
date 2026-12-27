//! Takes out what a page hides or names as clutter: the `removals` folder of
//! defuddle, without what follows the text itself, which is in `patterns.rs`.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use ego_tree::NodeId;
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use url::Url;

use crate::dom;
use crate::page::{self, Page, css, has, is_any, is_inside, parent, raw_text};
use crate::scorer;
use crate::selectors::{self, FOOTNOTE_LISTS, HIDDEN};

const HEADINGS: &[&str] = &["h1", "h2", "h3", "h4", "h5", "h6"];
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

/// Classes that show an element at some sizes of the window.
fn is_shown_at_some_size(element: ElementRef<'_>) -> bool {
    static SHOWN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:sm|md|lg|xl|2xl|min-\[|max-\[):(?:block|flex|grid|inline|table|contents)")
            .expect("a valid pattern")
    });
    element.value().classes().any(|class| SHOWN.is_match(class))
}

fn is_hidden(element: ElementRef<'_>) -> bool {
    static STYLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(?:^|;\s*)(?:display\s*:\s*none|visibility\s*:\s*hidden|opacity\s*:\s*0)(?:\s*!important)?\s*(?:;|$)",
        )
        .expect("a valid pattern")
    });
    if element.attr("style").is_some_and(|s| STYLE.is_match(s)) {
        return true;
    }
    if is_shown_at_some_size(element) {
        return false;
    }
    element.value().classes().any(|class| {
        let (variant, name) = class.rsplit_once(':').unwrap_or(("", class));
        // `empty:hidden` hides nothing that has something in it, and a variant
        // in brackets hides an element only in some state of the page.
        let is_always = !variant.contains('[')
            && (!variant.split(':').any(|part| part == "empty") || !element.has_children());
        matches!(name, "hidden" | "invisible") && is_always
    })
}

pub fn remove_hidden(page: &mut Page<'_>) {
    let all = page.html.select(css("[style], [class]"));
    // Sites hide the markup of a formula behind a picture of it.
    let holds_math =
        |element| is_any(element, &["math"]) || has(element, "math, [data-mathml], .katex-mathml");
    let hidden = all.filter(|element| is_hidden(*element) && !holds_math(*element));
    let hidden: Vec<_> = hidden.map(|element| element.id()).collect();
    for node in hidden {
        // Content a page is yet to show is read by a second attempt.
        page.remove(node, "hidden");
    }
}

/// Newsletters and old sites lay pages out in tables, so only the cells of a
/// table with headings are data.
fn is_data_cell(element: ElementRef<'_>) -> bool {
    if !is_any(element, &["tr", "td", "th"]) {
        return false;
    }
    let mut around = page::with_ancestors(element);
    let Some(table) = around.find(|above| is_any(*above, &["table"])) else {
        return false;
    };
    let is_head = |row: ElementRef<'_>| {
        is_any(row, &["tr"]) && row.child_elements().any(|cell| is_any(cell, &["th"]))
    };
    let is_data = table.child_elements().any(|child| {
        is_any(child, &["caption", "thead"])
            || is_head(child)
            || (is_any(child, &["tbody"]) && child.child_elements().any(is_head))
    });
    is_data && !has(table, "pre")
}

/// Pandoc and Quarto name a section by its heading.
fn is_named_by_heading(element: ElementRef<'_>, id: &str) -> bool {
    let is_level = |class: &str| {
        let level = class.to_lowercase();
        let level = level.strip_prefix("level").unwrap_or("");
        !level.is_empty() && level.bytes().all(|byte| byte.is_ascii_digit())
    };
    if !is_any(element, &["section"]) || !element.value().classes().any(is_level) {
        return false;
    }
    if id.starts_with("sec-") {
        return true;
    }
    let Some(heading) = element.select(css("h1, h2, h3, h4, h5, h6")).next() else {
        return false;
    };
    let heading = raw_text(heading).to_lowercase();
    let words = heading.split(|c: char| !c.is_alphanumeric());
    let slug = words.filter(|word| !word.is_empty()).collect::<Vec<_>>();
    let slug = slug.join("-");
    !slug.is_empty() && (id == slug || slug.ends_with(&format!("-{id}")))
}

fn is_clutter_by_name(element: ElementRef<'_>) -> bool {
    static ARBITRARY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[[^\]]*\]").expect("a valid pattern"));
    // Class names in code are about its syntax.
    if is_inside(element, &["code", "pre"]) || has(element, "pre") || is_data_cell(element) {
        return false;
    }
    let class = element.attr("class").unwrap_or_default();
    let mut names = ARBITRARY.replace_all(class, "").into_owned();
    let is_heading = is_any(element, HEADINGS);
    if !is_heading {
        for name in ["component", "test", "testid", "test-id", "qa", "cy"] {
            names.push(' ');
            names.push_str(element.attr(&format!("data-{name}")).unwrap_or_default());
        }
    }
    if !names.trim().is_empty() && selectors::names_clutter(&names) {
        return true;
    }
    // Headings, and terms in a paragraph, get an id from their own words.
    if is_heading || (is_any(element, INLINE) && is_inside(element, &["p"])) {
        return false;
    }
    let id = element.attr("id").unwrap_or_default().to_lowercase();
    !id.is_empty() && !is_named_by_heading(element, &id) && selectors::is_clutter_id(&id)
}

/// Notes for screen readers on links that open a new window. Other text for
/// screen readers is content.
fn link_notes(html: &Html, clutter: &HashSet<NodeId>) -> Vec<NodeId> {
    const NOTES: &str =
        r#"a [class*="sr-only"], a [class*="visually-hidden"], a [class*="screen-reader-text"]"#;
    static NOTE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^[\s,(–-]*(?:(?:link )?opens in (?:a )?new (?:window|tab)|new (?:window|tab)|external(?: link| site| website)?)[\s).]*$",
        )
        .expect("a valid pattern")
    });
    fn is_seen(element: ElementRef<'_>, unseen: &impl Fn(NodeId) -> bool) -> bool {
        element
            .children()
            .any(|child| match ElementRef::wrap(child) {
                Some(inner) => !unseen(inner.id()) && is_seen(inner, unseen),
                None => child
                    .value()
                    .as_text()
                    .is_some_and(|text| !text.trim().is_empty()),
            })
    }
    let all: Vec<_> = html.select(css(NOTES)).collect();
    let unseen = |node| clutter.contains(&node) || all.iter().any(|note| note.id() == node);
    let notes = all.iter().filter(|note| {
        let mut around = page::with_ancestors(**note);
        let link = around.find(|above| is_any(*above, &["a"]));
        !is_inside(**note, &["code", "pre"])
            && NOTE.is_match(&raw_text(**note))
            && link.is_some_and(|link| is_seen(link, &unseen))
    });
    notes.map(|note| note.id()).collect()
}

pub fn remove_clutter(page: &mut Page<'_>, by_name: bool, also_hidden: bool) {
    static EXACT: LazyLock<Selector> = LazyLock::new(|| {
        Selector::parse(&selectors::EXACT_SELECTORS.join(", ")).expect("valid selectors")
    });
    let mut clutter = Vec::new();
    for element in page.html.select(&EXACT) {
        let is_hidden = css(HIDDEN).matches(&element);
        let is_kept = if is_hidden {
            !also_hidden || is_shown_at_some_size(element)
        } else {
            let role = element.attr("role").unwrap_or_default();
            let is_unseen_dialog = !also_hidden && role.eq_ignore_ascii_case("dialog") && {
                let hidden = css(selectors::HIDDEN_ANY);
                page::with_ancestors(element).any(|above| hidden.matches(&above))
            };
            is_unseen_dialog || is_data_cell(element)
        };
        if !is_kept && !is_inside(element, &["pre", "code"]) {
            clutter.push((element.id(), "never content"));
        }
    }
    if by_name {
        let mut known: HashSet<_> = clutter.iter().map(|(node, _)| *node).collect();
        for element in page.html.select(css(selectors::NAMED)) {
            if !known.contains(&element.id()) && is_clutter_by_name(element) {
                known.insert(element.id());
                clutter.push((element.id(), "named as clutter"));
            }
        }
        let notes = link_notes(page.html, &known);
        clutter.extend(notes.into_iter().map(|note| (note, "note on a link")));
    }
    for (node, reason) in clutter {
        remove_one(page, node, reason);
    }
}

fn remove_one(page: &mut Page<'_>, node: NodeId, reason: &str) {
    let Some(element) = page.get(node).filter(|_| !page.holds_main(node)) else {
        return;
    };
    if is_any(element, &["a"]) && is_inside(element, HEADINGS) {
        return;
    }
    let lists = css(FOOTNOTE_LISTS);
    let is_footnotes = lists.matches(&element)
        || element.select(lists).next().is_some()
        || parent(element).is_some_and(|above| lists.matches(&above))
        || css("#footnotes .footnote-backref").matches(&element);
    if is_footnotes {
        return;
    }
    if is_any(element, &["button"]) {
        // A picture that opens larger is in a button. The rest of it is chrome.
        let media = element.select(css("img, picture, video"));
        let media: Vec<_> = media.map(|media| media.id()).collect();
        let is_in_text = is_inside(
            element,
            &[
                "p", "li", "td", "th", "span", "h1", "h2", "h3", "h4", "h5", "h6",
            ],
        );
        let kept = if media.is_empty() && is_in_text {
            element.children().map(|child| child.id()).collect()
        } else {
            media
        };
        if !kept.is_empty() {
            for inner in kept {
                if let Some(mut button) = page.html.tree.get_mut(node) {
                    button.insert_id_before(inner);
                }
            }
            dom::remove_node(page.html, node);
            return;
        }
    }
    page.remove(node, reason);
}

pub fn remove_low_scoring(page: &mut Page<'_>) {
    let blocks = "div, section, article, main, aside, header, footer, nav, content";
    let blocks = page.html.select(css(blocks));
    let low = blocks.filter(|block| {
        // Taking a cell out breaks its table, which is scored as a whole.
        !page.holds_main(block.id())
            && !is_inside(*block, &["pre", "td", "th"])
            && !scorer::is_likely_content(*block)
            && scorer::score_non_content(*block) < 0
    });
    for node in low.map(|block| block.id()).collect::<Vec<_>>() {
        page.remove(node, "scored as clutter");
    }
}

fn leading_number(text: &str) -> f64 {
    let digits = text.trim_start();
    let end = digits.find(|c: char| !c.is_ascii_digit() && c != '.');
    digits[..end.unwrap_or(digits.len())].parse().unwrap_or(0.0)
}

fn width_in_url(url: &str) -> Option<f64> {
    static WIDTH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?:width[=:/]|[/,?&]w[_:=])(\d+)").expect("a valid pattern"));
    WIDTH.captures(url)?[1].parse().ok()
}

/// Icons, trackers and the like, by the size a page gives them.
fn is_small_image(image: ElementRef<'_>) -> bool {
    const LEAST: f64 = 33.0;
    static ONE_TO_ONE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(\S+)\s+1x").expect("a valid pattern"));
    static STYLE: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        [r"width\s*:\s*(\d+)", r"height\s*:\s*(\d+)"]
            .map(|pattern| Regex::new(pattern).expect("a valid pattern"))
    });
    static LATEX: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\\[a-zA-Z]{2,}").expect("a valid pattern"));
    let style = image.attr("style").unwrap_or_default();
    let view = image.attr("viewbox").or(image.attr("viewBox"));
    let view: Vec<_> = view
        .unwrap_or_default()
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|part| !part.is_empty())
        .collect();
    let mut sizes = Vec::new();
    for (index, name) in ["width", "height"].into_iter().enumerate() {
        sizes.push(leading_number(image.attr(name).unwrap_or_default()));
        let styled = STYLE[index].captures(style);
        sizes.push(styled.map_or(0.0, |found| leading_number(&found[1])));
        if view.len() == 4 {
            sizes.push(leading_number(view[index + 2]));
        }
    }
    sizes.retain(|size| *size > 0.0);
    if sizes.is_empty() {
        let set = image.attr("srcset").unwrap_or_default();
        let given = ONE_TO_ONE.captures(set);
        sizes.extend(given.and_then(|found| width_in_url(&found[1])));
    }
    let is_formula = LATEX.is_match(image.attr("alt").unwrap_or_default())
        || css(".latex, .tex, [data-latex], [data-math]").matches(&image);
    !is_formula && sizes.iter().any(|size| *size < LEAST)
}

/// A tiny picture that stands in for one a script would load.
pub fn is_placeholder(source: &str) -> bool {
    const LONGEST: usize = 133;
    let Some((kind, data)) = source
        .strip_prefix("data:image/")
        .and_then(|rest| rest.split_once(";base64,"))
    else {
        return false;
    };
    kind != "svg+xml" && data.len() < LONGEST
}

pub fn remove_small_images(page: &mut Page<'_>) {
    let is_removed = |image: &ElementRef<'_>| {
        let is_given = |name| image.attr(name).is_some_and(|value| !value.is_empty());
        let has_other = [
            "srcset",
            "data-src",
            "data-srcset",
            "data-lazy-src",
            "data-original",
        ]
        .into_iter()
        .any(is_given);
        let source = image.attr("src").unwrap_or_default();
        let is_empty = is_any(*image, &["img"])
            && !has_other
            && (source.is_empty() || (is_placeholder(source) && !is_inside(*image, &["picture"])));
        is_empty || is_small_image(*image)
    };
    let images = page.html.select(css("img, svg")).filter(is_removed);
    for node in images.map(|image| image.id()).collect::<Vec<_>>() {
        page.remove(node, "small image");
    }
}

/// The address and the size of every picture in a `srcset`. Addresses hold
/// commas of their own.
pub fn source_set(set: &str) -> Vec<(String, f64)> {
    static ENTRY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(.+?)\s+(\d+(?:\.\d+)?)[wx]").expect("a valid pattern"));
    let entries = ENTRY.captures_iter(set).map(|entry| {
        let url = entry[1].trim().trim_start_matches(',').trim_start();
        (url.to_string(), leading_number(&entry[2]))
    });
    entries
        .filter(|(url, _)| !url.is_empty() && !url.starts_with("data:image/svg+xml"))
        .collect()
}

pub fn largest_source(set: &str) -> Option<String> {
    let mut largest: Option<(String, f64)> = None;
    for (url, size) in source_set(set) {
        if largest.as_ref().is_none_or(|(_, most)| size > *most) {
            largest = Some((url, size));
        }
    }
    let only = || set.split_whitespace().next().map(str::to_string);
    largest.map(|(url, _)| url).or_else(only)
}

/// The file name of a picture without the words for its size, so that copies
/// of one picture share it.
fn image_stem(source: &str) -> String {
    static SIZE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^(?:large|medium|small|thumb|thumbnail|full|original|scaled|\d+x\d+|\d+x|[wh]\d+|\d+[wh])$",
        )
        .expect("a valid pattern")
    });
    let base = Url::parse("https://example.invalid").ok();
    let url = base.and_then(|base| base.join(source).ok());
    let path = url.map_or_else(
        || source.to_string(),
        |url| {
            // Image services name the file in `?url=`.
            let mut pairs = url.query_pairs();
            let inner = pairs.find(|(name, _)| name == "url");
            let inner = inner.and_then(|(_, inner)| url.join(&inner).ok());
            inner.unwrap_or(url).path().to_string()
        },
    );
    let name = path.rsplit('/').next().unwrap_or_default().to_lowercase();
    let name = match name.rsplit_once('.') {
        Some((stem, kind)) if kind.bytes().all(|byte| byte.is_ascii_alphanumeric()) => stem,
        _ => &name,
    };
    let words = name.split(['-', '_', '.', '@']);
    let words = words.filter(|word| !word.is_empty() && !SIZE.is_match(word));
    words.collect::<Vec<_>>().join("-")
}

fn attribute(image: ElementRef<'_>, name: &str) -> String {
    image.attr(name).unwrap_or_default().trim().to_string()
}

fn without_scheme(url: &str) -> &str {
    let url = url.strip_prefix("https://").unwrap_or(url);
    let url = url.strip_prefix("http://").unwrap_or(url);
    url.split('?').next().unwrap_or_default()
}

/// Copies of a picture that a page keeps beside it, for a reader mode or for
/// loading late. Pictures apart in the text are the writer's own.
pub fn remove_copied_images(page: &mut Page<'_>) {
    for figure in page.find("figure") {
        let Some(figure) = page.still(figure) else {
            continue;
        };
        let mut groups: Vec<((String, String), Vec<NodeId>)> = Vec::new();
        for image in figure.select(css("img")) {
            let source = image.attr("src").filter(|source| !source.is_empty());
            let set = || largest_source(image.attr("srcset").unwrap_or_default());
            let source = source.map(str::to_string).or_else(set);
            let Some(source) = source.filter(|source| !source.starts_with("data:")) else {
                continue;
            };
            let key = (attribute(image, "alt"), image_stem(&source));
            match groups.iter_mut().find(|(other, _)| *other == key) {
                Some((_, copies)) => copies.push(image.id()),
                None => groups.push((key, vec![image.id()])),
            }
        }
        let bare = groups.extract_if(.., |((alt, _), _)| alt.is_empty());
        for ((alt, stem), copies) in bare.collect::<Vec<_>>() {
            match groups.iter_mut().find(|((_, other), _)| *other == stem) {
                Some((_, labeled)) => labeled.extend(copies),
                None => groups.push(((alt, stem), copies)),
            }
        }
        for ((alt, _), copies) in groups {
            let source = |node| page.get(node).map(|image| attribute(image, "src"));
            let is_repeated =
                !alt.is_empty() && copies.iter().all(|copy| source(*copy) == source(copies[0]));
            if !is_repeated {
                keep_best_image(page, &copies);
            }
        }
    }

    let images = page.find("img");
    for pair in images.windows(2) {
        let (Some(first), Some(second)) = (page.still(pair[0]), page.still(pair[1])) else {
            continue;
        };
        let source = |image| {
            let source = attribute(image, "src");
            let is_real = !source.is_empty() && !source.starts_with("data:");
            (is_real && !is_inside(image, &["figure"])).then_some(source)
        };
        let alt = attribute(first, "alt");
        let is_pair = !alt.is_empty() && alt == attribute(second, "alt");
        let sources = (source(first), source(second));
        let is_copy = matches!(&sources, (Some(one), Some(other)) if one != other);
        if is_pair && is_copy && !is_text_between(first, second) {
            keep_best_image(page, pair);
        }
    }

    // A small picture that links to the large one, which is shown beside it.
    for image in images {
        let Some(found) = page
            .still(image)
            .filter(|image| !is_inside(*image, &["a", "figure"]))
        else {
            continue;
        };
        let source = attribute(found, "src");
        let is_linked = |link: ElementRef<'_>| {
            let target = link.attr("href").filter(|_| is_any(link, &["a"]));
            target.is_some_and(|target| {
                has(link, "img") && without_scheme(target) == without_scheme(&source)
            })
        };
        let is_real = !source.is_empty() && !source.starts_with("data:");
        if is_real && parent(found).is_some_and(|around| around.child_elements().any(is_linked)) {
            page.remove(image, "copy of a linked picture");
        }
    }
}

fn is_text_between(first: ElementRef<'_>, second: ElementRef<'_>) -> bool {
    let after = page::with_ancestors(first).flat_map(|element| element.next_siblings());
    for node in after {
        for inner in node.descendants() {
            if inner.id() == second.id() {
                return false;
            }
            if inner
                .value()
                .as_text()
                .is_some_and(|text| !text.trim().is_empty())
            {
                return true;
            }
        }
    }
    true
}

fn keep_best_image(page: &mut Page<'_>, copies: &[NodeId]) {
    let rank = |node| {
        let Some(image) = page.get(node) else {
            return (0, 0.0);
        };
        let tier = if !attribute(image, "srcset").is_empty() {
            2
        } else {
            i32::from(is_inside(image, &["picture"]))
        };
        (tier, width_in_url(&attribute(image, "src")).unwrap_or(0.0))
    };
    let mut best = copies[0];
    for copy in &copies[1..] {
        if rank(*copy) > rank(best) {
            best = *copy;
        }
    }
    for copy in copies.iter().filter(|copy| **copy != best) {
        for name in ["alt", "src"] {
            let given = |node| page.get(node).map(|image| attribute(image, name));
            let value = given(*copy).filter(|value| !value.is_empty());
            let is_missing = given(best).is_none_or(|value| value.is_empty());
            if let Some(value) = value.filter(|_| is_missing) {
                dom::set_attr(page.html, best, name, &value);
            }
        }
        page.remove(*copy, "copy of a picture");
    }
}

/// Takes the picture that stands for the page out of its content, unless it has
/// a caption, and gives back the largest address it has.
pub fn remove_cover(page: &mut Page<'_>, cover: &str) -> Option<String> {
    static CROP: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r",w_\d+|,c_\w+").expect("a valid pattern"));
    let is_cover = |node: &NodeId| {
        let source = page.get(*node).map(|image| attribute(image, "src"));
        source.is_some_and(|source| {
            !source.starts_with("data:") && without_scheme(&source) == without_scheme(cover)
        })
    };
    let node = page.find("img").into_iter().find(is_cover)?;
    let image = page.get(node)?;
    let largest = largest_source(&attribute(image, "srcset"));
    let largest = largest.unwrap_or_else(|| attribute(image, "src"));
    let figure = page::with_ancestors(image).find(|above| is_any(*above, &["figure"]));
    if !figure.is_some_and(|figure| has(figure, "figcaption")) {
        page.remove(node, "the page's own picture");
    }
    Some(CROP.replace_all(&largest, "").into_owned())
}

/// Footnotes that a page keeps outside of its content.
pub fn adopt_footnotes(page: &mut Page<'_>) {
    static TITLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(foot\s*notes?|end\s*notes?|notes?|references?)$")
            .expect("a valid pattern")
    });
    let named = r#"[class*="footnote" i], [id*="footnote" i]"#;
    let outside = page.html.select(css(named)).filter(|element| {
        let heading = element.select(css("h1, h2, h3, h4, h5, h6")).next();
        is_any(*element, &["div", "section", "aside"])
            && !page.holds_main(element.id())
            && !dom::is_ancestor(page.html, element.id(), page.main)
            && heading.is_some_and(|heading| TITLE.is_match(raw_text(heading).trim()))
    });
    for node in outside.map(|element| element.id()).collect::<Vec<_>>() {
        if let Some(mut main) = page.html.tree.get_mut(page.main) {
            main.append_id(node);
        }
    }
}

/// The hidden element with the most text, for a page whose content waits for a
/// script to show it.
pub fn largest_hidden(html: &Html) -> Option<NodeId> {
    const LEAST_WORDS: usize = 30;
    let hidden = html.select(css(selectors::HIDDEN_ANY));
    let hidden = hidden.filter(|element| {
        let class = element.attr("class").unwrap_or_default();
        !class.contains("math")
    });
    let words: HashMap<_, _> = hidden
        .map(|element| (element.id(), page::words(element)))
        .collect();
    let most = *words.values().max()?;
    let mut order = html.tree.root().descendants().map(|node| node.id());
    let first = order.find(|node| words.get(node) == Some(&most));
    first.filter(|_| most >= LEAST_WORDS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(html: &str, clean: impl Fn(&mut Page<'_>)) -> String {
        let mut html = Html::parse_document(html);
        let body = html.select(css("body")).next().map(|body| body.id());
        let main = html.select(css("article")).next().map(|main| main.id());
        let main = main.or(body).expect("a page has a body");
        let mut page = Page {
            html: &mut html,
            main,
            removals: None,
        };
        clean(&mut page);
        dom::inner_html(&html, body.expect("a page has a body"))
    }

    #[test]
    fn what_a_page_hides_goes() {
        for hidden in [
            r#"<p style="display: none">x</p>"#,
            r#"<p style="color:red;opacity:0">x</p>"#,
            r#"<p class="invisible">x</p>"#,
            r#"<p class="sm:hidden">x</p>"#,
        ] {
            assert_eq!(after(hidden, remove_hidden), "", "{hidden}");
        }
        for shown in [
            r#"<p class="hidden sm:block">x</p>"#,
            r#"<p class="empty:hidden">x</p>"#,
            r#"<p class="[&amp;_a]:hidden">x</p>"#,
            r#"<p style="opacity:0.8">x</p>"#,
            r#"<span style="display:none"><math>x</math></span>"#,
        ] {
            assert_ne!(after(shown, remove_hidden), "", "{shown}");
        }
    }

    #[test]
    fn clutter_goes_by_its_name_and_content_stays() {
        let clean = |page: &mut Page<'_>| remove_clutter(page, true, true);
        for clutter in [
            "<nav>x</nav>",
            r#"<div class="newsletter-signup">x</div>"#,
            r#"<div id="feedback-form">x</div>"#,
            r#"<p aria-hidden="true">x</p>"#,
        ] {
            assert_eq!(after(clutter, clean), "", "{clutter}");
        }
        for content in [
            r#"<h2 id="related-work">x</h2>"#,
            r#"<div id="loopsandfeedback">x</div>"#,
            r#"<p aria-hidden="true" class="paywall">x</p>"#,
            r#"<pre><span class="comment">x</span></pre>"#,
            r#"<header><p>x</p><p>y</p></header>"#,
            r#"<div class="sidebar"><article>x</article></div>"#,
            r#"<p>a <span class="sr-only">x</span></p>"#,
        ] {
            assert_ne!(after(content, clean), "", "{content}");
        }
        let link = r#"<a href="/">site<span class="sr-only"> (opens in new tab)</span></a>"#;
        assert_eq!(after(link, clean), r#"<a href="/">site</a>"#);
    }

    #[test]
    fn a_button_leaves_its_words_or_its_picture() {
        let clean = |page: &mut Page<'_>| remove_clutter(page, true, true);
        let term = "<p>A <button>term</button> here.</p>";
        assert_eq!(after(term, clean), "<p>A term here.</p>");
        let zoom = r#"<div><button><img src="a.png">Zoom</button></div>"#;
        assert_eq!(after(zoom, clean), r#"<div><img src="a.png"></div>"#);
    }

    #[test]
    fn small_and_empty_images_go() {
        let page = r#"<img src="a.png" width="16"><img><img src="b.png" style="height: 20px">
            <img src="data:image/gif;base64,R0lGOD"><img src="c.png" width="600">
            <img src="data:image/gif;base64,R0lGOD" data-src="d.png"><img src="e.png" width="20" alt="\frac{1}{2}">"#;
        let kept = after(page, remove_small_images);
        assert_eq!(kept.matches("<img").count(), 3, "{kept}");
        for name in ["c.png", "d.png", "e.png"] {
            assert!(kept.contains(name), "{kept}");
        }
    }

    #[test]
    fn copies_of_a_picture_go_and_different_pictures_stay() {
        let copies = r#"<figure><img src="/a-150x150.jpg" alt="Ink"><img src="/a.jpg" srcset="/a.jpg 900w"></figure>"#;
        let kept = after(copies, remove_copied_images);
        assert_eq!(kept.matches("<img").count(), 1, "{kept}");
        assert!(
            kept.contains("/a.jpg 900w") && kept.contains("Ink"),
            "{kept}"
        );
        let gallery = r#"<figure><img src="/a.jpg" alt="image"><img src="/b.jpg" alt="image"></figure>
            <p><img src="/c.jpg" alt="image"> and <img src="/d.jpg" alt="image"></p>"#;
        let kept = after(gallery, remove_copied_images);
        assert_eq!(kept.matches("<img").count(), 4, "{kept}");
        let linked = r#"<div><a href="/f.jpg"><img src="/t.jpg"></a><img src="/f.jpg"></div>"#;
        let kept = after(linked, remove_copied_images);
        assert_eq!(kept.matches("<img").count(), 1, "{kept}");
    }

    #[test]
    fn the_largest_picture_of_a_set_is_found_past_commas() {
        let set =
            "https://a.example/w_400,c_fill/a.png 400w, https://a.example/w_900,c_fill/a.png 900w";
        let largest = largest_source(set);
        assert_eq!(
            largest.as_deref(),
            Some("https://a.example/w_900,c_fill/a.png")
        );
        assert_eq!(largest_source("/only.png").as_deref(), Some("/only.png"));
    }
}
