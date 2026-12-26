//! Pictures as the page meant them to be seen: the largest file of each set,
//! the ones that wait for a script, and a caption beside its picture.

use std::sync::LazyLock;

use ego_tree::NodeId;
use regex::Regex;
use scraper::ElementRef;

use crate::cleanup::{is_placeholder, largest_source};
use crate::dom;
use crate::page::{self, Page, css, has, is_any, parent, text};
use crate::standardize::is_dangerous_uri;
use crate::tidy::is_block;

macro_rules! pattern {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new($pattern).expect("a valid pattern"));
    };
}

pattern!(
    PICTURE_FILE,
    r"(?i)\.(?:jpg|jpeg|png|webp|gif|avif)(?:\?.*)?$"
);
pattern!(WIDTH, r"\s(\d+)w");
pattern!(
    FILE_NAME,
    r"(?i)^[\w\-./\\]+\.(?:jpg|jpeg|png|gif|webp|svg)$"
);
pattern!(DATE_OR_NUMBER, r"^(?:\d+|\d{4}-\d{2}-\d{2})$");

pub fn tidy(page: &mut Page<'_>) {
    for picture in page.find("picture") {
        choose_source(page, picture);
    }
    for picture in page.find("uni-image-full-width") {
        read_uni_image(page, picture);
    }
    load_lazy(page);
    for span in page.find("span") {
        if page.still(span).is_some_and(|span| has(span, "img")) {
            unwrap_span(page, span);
        }
    }
    for figure in page.find("figure, p") {
        let Some(element) = page.still(figure) else {
            continue;
        };
        let is_captioned = is_any(element, &["figure"]) || has(element, r#"[class*="caption"]"#);
        // Each figure of a gallery has a caption of its own.
        if is_captioned && has(element, "img, video, picture") && !has(element, "figure") {
            caption(page, figure);
        }
    }
}

fn is_picture_url(url: &str) -> bool {
    let names_one = || {
        ["image", "img", "photo"]
            .iter()
            .any(|word| url.contains(word))
    };
    !url.trim().is_empty()
        && !url.starts_with("data:")
        && (PICTURE_FILE.is_match(url) || names_one())
}

/// The set that a page falls back to, or else the widest.
fn best_set(sources: &[ElementRef<'_>]) -> Option<String> {
    let set = |source: &ElementRef<'_>| source.attr("srcset").map(str::to_string);
    if let Some(source) = sources.iter().find(|source| source.attr("media").is_none()) {
        return set(source);
    }
    let width = |source: &&ElementRef<'_>| {
        let found = WIDTH.captures(source.attr("srcset")?)?;
        found[1].parse::<u32>().ok()
    };
    let widest = sources.iter().rev().max_by_key(width);
    widest.or(sources.first()).and_then(set)
}

fn choose_source(page: &mut Page<'_>, picture: NodeId) {
    let Some(element) = page.still(picture) else {
        return;
    };
    let sources: Vec<_> = element.select(css("source")).collect();
    let set = best_set(&sources);
    let sources: Vec<_> = sources.iter().map(|source| source.id()).collect();
    let image = element.select(css("img")).next();
    let own = |name| image.and_then(|image| image.attr(name)).unwrap_or_default();
    let (own_source, own_set) = (own("src").to_string(), own("srcset").to_string());
    let largest = |set: &str| largest_source(set).filter(|url| is_picture_url(url));
    let source = set.as_deref().and_then(largest);
    let source = source.or_else(|| {
        let is_own_usable = is_picture_url(&own_source);
        (!is_own_usable).then(|| largest(&own_set)).flatten()
    });
    let image = match image.map(|image| image.id()) {
        Some(image) => image,
        None if set.is_some() => {
            let image = page.create("img");
            page.set_children(picture, &[image]);
            image
        }
        None => return,
    };
    if let Some(set) = set {
        dom::set_attr(page.html, image, "srcset", &set);
    }
    if let Some(source) = source {
        dom::set_attr(page.html, image, "src", &source);
    }
    for source in sources {
        dom::remove_node(page.html, source);
    }
}

/// The element that Google's own blog shows its pictures with.
fn read_uni_image(page: &mut Page<'_>, picture: NodeId) {
    let Some(element) = page.still(picture) else {
        return;
    };
    let Some(image) = element.select(css("img")).next() else {
        return;
    };
    let loading = image.attr("data-loading").unwrap_or_default();
    let loading: Option<serde_json::Value> = serde_json::from_str(loading).ok();
    let desktop = loading.as_ref().and_then(|sizes| sizes["desktop"].as_str());
    let desktop = desktop
        .filter(|url| is_picture_url(url))
        .map(str::to_string);
    let alt = element.attr("alt-text").map(str::to_string);
    let alt = alt.filter(|_| image.attr("alt").unwrap_or_default().is_empty());
    let caption = element.select(css("figcaption")).next();
    let mut parts = vec![image.id()];
    parts.extend(caption.map(|caption| caption.id()));
    if let Some(desktop) = desktop {
        dom::set_attr(page.html, parts[0], "src", &desktop);
    }
    if let Some(alt) = alt {
        dom::set_attr(page.html, parts[0], "alt", &alt);
    }
    page.set_children(picture, &parts);
    page.rename(picture, "figure");
}

/// Pages keep the address of a picture that is not on screen yet in other
/// attributes.
fn load_lazy(page: &mut Page<'_>) {
    const WAITING: [(&str, &[&str]); 2] = [
        ("src", &["data-src", "data-original", "data-lazy-src"]),
        ("srcset", &["data-srcset", "data-lazy-srcset"]),
    ];
    for image in page.find("img") {
        let Some(element) = page.get(image) else {
            continue;
        };
        let given = |name: &str| {
            let value = element.attr(name).unwrap_or_default().trim();
            (!value.is_empty() && !is_dangerous_uri(value)).then(|| value.to_string())
        };
        let found = WAITING.map(|(name, waiting)| (name, waiting.iter().find_map(|it| given(it))));
        let source = found[0].1.as_deref().or(element.attr("src"));
        let source = source.unwrap_or_default();
        let loader =
            given("data-image-loader").filter(|_| source.is_empty() || is_placeholder(source));
        for (name, value) in found.into_iter().chain([("src", loader)]) {
            if let Some(value) = value {
                dom::set_attr(page.html, image, name, &value);
            }
        }
        for (_, waiting) in WAITING {
            for name in waiting {
                dom::remove_attr(page.html, image, name);
            }
        }
    }
}

fn is_picture(element: ElementRef<'_>) -> bool {
    is_any(element, &["img", "video", "picture", "source"])
}

/// The pictures of an element, where a `picture` is one with its image.
fn pictures(element: ElementRef<'_>) -> Vec<NodeId> {
    let is_one = |found: &ElementRef<'_>| {
        is_any(*found, &["picture"])
            || !page::is_inside(*found, &["picture"])
                && !is_placeholder(found.attr("src").unwrap_or_default())
    };
    let found = element.select(css("picture, img")).filter(is_one);
    let found: Vec<_> = found.map(|found| found.id()).collect();
    if found.is_empty() {
        let video = element.select(css("video, img")).next();
        return video.map(|video| video.id()).into_iter().collect();
    }
    found
}

enum Caption {
    Element(NodeId),
    Alt(String),
}

fn find_caption(element: ElementRef<'_>) -> Option<Caption> {
    const NAMED: &str = r#"[class*="caption"], [class*="description"], [class*="alt"], [class*="title"], [class*="credit"], [class*="text"], [aria-label], [title]"#;
    const WORDS: &[&str] = &["em", "strong", "span", "i", "b", "small", "cite"];
    let has_text = |found: &ElementRef<'_>| !text(*found).is_empty();
    let id = |found: ElementRef<'_>| Caption::Element(found.id());
    if let Some(found) = element.select(css("figcaption")).next() {
        return Some(id(found));
    }
    let mut named = element
        .select(css(NAMED))
        .filter(|found| !is_picture(*found));
    if let Some(found) = named.find(has_text) {
        return Some(id(found));
    }
    let image = element.select(css("img")).next();
    let alt = image
        .and_then(|image| image.attr("alt"))
        .unwrap_or_default()
        .trim();
    if !alt.is_empty() {
        return Some(Caption::Alt(alt.to_string()));
    }
    let siblings = parent(element)
        .into_iter()
        .flat_map(|parent| parent.child_elements());
    let mut siblings = siblings.filter(|sibling| sibling.id() != element.id());
    let beside = siblings.find(|sibling| {
        let named = sibling.value().classes().any(|class| {
            let words = ["caption", "credit", "text", "description"];
            words.iter().any(|word| class.contains(word))
        });
        named && has_text(sibling)
    });
    if let Some(found) = beside {
        return Some(id(found));
    }
    let images: Vec<_> = element.select(css("img")).collect();
    let after = images.iter().find_map(|image| {
        let mut after = image.next_siblings().filter_map(ElementRef::wrap);
        after.find(|next| is_any(*next, WORDS) && has_text(next))
    });
    let around = || {
        let parents = images.iter().filter_map(|image| parent(*image));
        let mut words =
            parents.flat_map(|parent| parent.select(css("em, strong, span, i, b, small, cite")));
        words.find(has_text)
    };
    after.or_else(around).map(id)
}

fn is_meaningful(caption: &str) -> bool {
    let caption = caption.trim();
    page::length(caption) >= 10
        && !caption.starts_with("http://")
        && !caption.starts_with("https://")
        && !FILE_NAME.is_match(caption)
        && !DATE_OR_NUMBER.is_match(caption)
}

/// The words of a caption that says the same twice, or that holds a picture.
fn words_once(caption: ElementRef<'_>) -> Option<String> {
    const LEAST: usize = 10;
    let mut seen: Vec<&str> = Vec::new();
    let mut is_repeated = false;
    for text in caption.text() {
        let text = text.trim();
        if seen.contains(&text) && page::length(text) >= LEAST {
            is_repeated = true;
        } else if !text.is_empty() {
            seen.push(text);
        }
    }
    let holds_picture = has(caption, "img, picture, video, figure");
    (is_repeated || holds_picture).then(|| seen.join(" "))
}

/// Puts a caption and the pictures of an element, each with its own link, into
/// a figure. Without a caption that says something, nothing changes.
fn caption(page: &mut Page<'_>, container: NodeId) -> bool {
    let Some(element) = page.get(container) else {
        return false;
    };
    let pictures = pictures(element);
    let Some(caption) = find_caption(element).filter(|_| !pictures.is_empty()) else {
        return false;
    };
    let (words, source) = match &caption {
        Caption::Alt(alt) => (Some(alt.clone()), None),
        Caption::Element(found) => {
            let Some(found) = page.get(*found) else {
                return false;
            };
            if !is_meaningful(&text(found)) {
                return false;
            }
            (words_once(found), Some(found.id()))
        }
    };
    if words.as_deref().is_some_and(|words| !is_meaningful(words)) {
        return false;
    }
    // Words that no caption holds would be lost.
    let is_outside = |node: ego_tree::NodeRef<'_, scraper::Node>| {
        let text = node.value().as_text();
        text.is_some_and(|text| !text.trim().is_empty())
            && !node.ancestors().any(|above| {
                Some(above.id()) == source
                    || above.id() != container && pictures.contains(&above.id())
            })
    };
    let is_outside = |element: ElementRef<'_>| element.descendants().any(is_outside);
    if page.get(container).is_some_and(is_outside) {
        return false;
    }
    let mut parts: Vec<_> = pictures
        .into_iter()
        .map(|picture| with_link(page, picture, container))
        .collect();
    let line = page.create("figcaption");
    match (words, source) {
        (Some(words), _) => page.append_text(line, &words),
        (None, Some(source)) => page.take_children(line, source),
        (None, None) => {}
    }
    if let Some(source) = source {
        dom::remove_node(page.html, source);
    }
    parts.push(line);
    page.set_children(container, &parts);
    page.rename(container, "figure");
    true
}

/// A picture that was linked inside of its container stays linked.
fn with_link(page: &mut Page<'_>, picture: NodeId, container: NodeId) -> NodeId {
    let link = page.get(picture).and_then(|picture| {
        let mut around = page::with_ancestors(picture).take_while(|above| above.id() != container);
        let link = around.find(|above| above.value().name() == "a")?;
        link.attr("href").map(str::to_string)
    });
    let Some(href) = link else {
        return picture;
    };
    let link = page.create("a");
    dom::set_attr(page.html, link, "href", &href);
    page.set_children(link, &[picture]);
    link
}

/// A span around a picture is there for its looks.
fn unwrap_span(page: &mut Page<'_>, span: NodeId) {
    let Some(element) = page.get(span) else {
        return;
    };
    let holds_block = element
        .child_elements()
        .any(|child| is_block(child.value().name()));
    if holds_block || caption(page, span) {
        return;
    }
    let Some(element) = page.get(span) else {
        return;
    };
    let pictures = pictures(element);
    let holds_text = !text(element).is_empty();
    if let [picture] = pictures[..]
        && !holds_text
    {
        let image = page.get(picture).filter(|it| is_any(*it, &["picture"]));
        let image = image.and_then(|picture| picture.select(css("img")).next());
        let image = image.map_or(picture, |image| image.id());
        let picture = with_link(page, image, span);
        page.replace(span, picture);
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
        tidy(&mut page);
        dom::inner_html(&html, main)
    }

    #[test]
    fn a_picture_is_the_largest_that_its_page_has() {
        let sources = r#"<picture><source media="(a)" srcset="s.webp 200w"><source srcset="m.webp 400w, l,1.webp 800w"><img src="t.gif"></picture>"#;
        let tidied = tidied(sources);
        assert!(tidied.contains(r#"src="l,1.webp""#), "{tidied}");
        assert!(!tidied.contains("<source"), "{tidied}");
    }

    #[test]
    fn a_picture_that_waits_for_a_script_is_loaded() {
        for waiting in [
            r#"<img src="data:image/gif;base64,R0lGOD" data-src="a.jpg">"#,
            r#"<img data-original="a.jpg" src="blank.png">"#,
            r#"<img data-image-loader="a.jpg">"#,
        ] {
            assert!(tidied(waiting).contains(r#"src="a.jpg""#), "{waiting}");
        }
        let unsafe_one = tidied(r#"<img data-src="javascript:x">"#);
        assert!(!unsafe_one.contains("javascript"), "{unsafe_one}");
    }

    #[test]
    fn a_caption_goes_with_its_picture_and_keeps_its_links() {
        let expected = r#"<figure><a href="/full"><img src="a.jpg"></a><figcaption>A bottle of <a href="/ink">black ink</a></figcaption></figure>"#;
        for captioned in [
            r#"<figure><div><a href="/full"><img src="a.jpg"></a></div><figcaption>A bottle of <a href="/ink">black ink</a></figcaption></figure>"#,
            r#"<p><a href="/full"><img src="a.jpg"></a><span class="caption">A bottle of <a href="/ink">black ink</a></span></p>"#,
        ] {
            assert_eq!(tidied(captioned), expected);
        }
        for prose in [
            r#"<p><span>Before <img src="a.jpg" alt="A bottle of ink"> after</span></p>"#,
            r#"<p><span>Before <img src="a.jpg"><i title="x">A bottle of ink</i> after</span></p>"#,
        ] {
            assert_eq!(tidied(prose), prose);
        }
        let gallery = r#"<figure><figure><img src="a.jpg"></figure><figure><img src="b.jpg"></figure><figcaption>Two bottles of ink</figcaption></figure>"#;
        assert_eq!(tidied(gallery), gallery);
    }
}
