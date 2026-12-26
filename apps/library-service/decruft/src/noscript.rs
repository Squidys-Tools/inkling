//! Pictures that a page shows only to those without scripts, and others wait
//! for a script to load.

use ego_tree::NodeId;
use scraper::node::Element;
use scraper::{ElementRef, Html, Node};

use crate::dom;
use crate::page::{self, css, is_any, parent};

/// Gives a picture that waits for a script the address from the `noscript`
/// beside it, or puts the `noscript`'s own picture where there is none.
pub fn resolve_noscript_images(html: &mut Html) {
    let found: Vec<_> = html
        .select(css("noscript"))
        .filter_map(|noscript| {
            let image = image_of(noscript)?;
            let waiting = waiting_beside(noscript).map(|waiting| waiting.id());
            let is_shown = waiting.is_some() || is_alone_where_pictures_are(noscript);
            is_shown.then(|| (noscript.id(), image, waiting))
        })
        .collect();
    for (noscript, image, waiting) in found {
        if let Some(waiting) = waiting {
            for name in ["src", "srcset"] {
                if let Some(value) = image.attr(name).filter(|value| !value.is_empty()) {
                    dom::set_attr(html, waiting, name, value);
                }
            }
        } else {
            insert_before(html, noscript, image);
        }
        dom::remove_node(html, noscript);
    }
}

fn insert_before(html: &mut Html, node: NodeId, element: Element) {
    let new = html.tree.orphan(Node::Element(element)).id();
    if let Some(mut node) = html.tree.get_mut(node) {
        node.insert_id_before(new);
    }
}

/// The parser leaves what a `noscript` holds as text or as elements.
fn image_of(noscript: ElementRef<'_>) -> Option<Element> {
    let real = |image: ElementRef<'_>| {
        let source = image.attr("src").unwrap_or_default();
        (!is_missing(source)).then(|| image.value().clone())
    };
    if let Some(image) = noscript.select(css("img")).find_map(real) {
        return Some(image);
    }
    let inner = Html::parse_fragment(&page::raw_text(noscript));
    inner.select(css("img")).find_map(real)
}

/// A picture without an address that is in one of the three nodes before or
/// after.
fn waiting_beside(noscript: ElementRef<'_>) -> Option<ElementRef<'_>> {
    let before = noscript.prev_siblings().take(3);
    let after = noscript.next_siblings().take(3);
    let beside = before.chain(after).filter_map(ElementRef::wrap);
    let mut images = beside.flat_map(|element| {
        let own = is_any(element, &["img"]).then_some(element);
        own.into_iter().chain(element.select(css("img")))
    });
    images.find(|image| {
        image.attr("data-src").is_some() || is_missing(image.attr("src").unwrap_or_default())
    })
}

/// Whether this is a place for a picture and has none, unlike that of a
/// picture that only counts visits.
fn is_alone_where_pictures_are(noscript: ElementRef<'_>) -> bool {
    const PLACES: &[&str] = &["image", "img", "picture", "photo", "media", "lazy"];
    let Some(around) = parent(noscript) else {
        return false;
    };
    let class = |element: ElementRef<'_>| element.attr("class").unwrap_or_default().to_lowercase();
    let figure = page::with_ancestors(noscript).find(|above| is_any(*above, &["figure"]));
    let own = class(around);
    let is_place = figure.is_some()
        || is_any(around, &["picture"])
        || PLACES.iter().any(|word| own.contains(word))
        || around
            .child_elements()
            .any(|beside| class(beside).contains("lazy"));
    let mut others = figure.unwrap_or(around).select(css("img"));
    is_place && !others.any(|image| !is_missing(image.attr("src").unwrap_or_default()))
}

/// Whether an address is missing, or that of a tiny picture that stands in
/// for the real one.
fn is_missing(source: &str) -> bool {
    let source = source.trim();
    matches!(source, "" | "#" | "about:blank") || source.starts_with("data:")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promotes_noscript_img_over_placeholder() {
        let html_str = r#"<html><body>
            <img src="data:image/gif;base64,R0lGODlhAQABAAAA" data-src="lazy.jpg">
            <noscript><img src="real.jpg"></noscript>
        </body></html>"#;
        let mut doc = Html::parse_document(html_str);
        resolve_noscript_images(&mut doc);
        let output = dom::outer_html(&doc, doc.tree.root().id());
        assert!(output.contains(r#"src="real.jpg""#));
        assert!(!output.contains("noscript"));
    }

    #[test]
    fn ignores_noscript_without_img() {
        let html_str = r"<html><body>
            <noscript><p>Enable JavaScript</p></noscript>
        </body></html>";
        let mut doc = Html::parse_document(html_str);
        resolve_noscript_images(&mut doc);
        let output = dom::outer_html(&doc, doc.tree.root().id());
        assert!(output.contains("noscript"));
    }

    #[test]
    fn ignores_noscript_without_nearby_placeholder() {
        let html_str = r#"<html><body>
            <div><img src="normal.jpg"></div>
            <p>some text</p>
            <p>more text</p>
            <p>even more text</p>
            <p>far away</p>
            <noscript><img src="real.jpg"></noscript>
        </body></html>"#;
        let mut doc = Html::parse_document(html_str);
        resolve_noscript_images(&mut doc);
        let output = dom::outer_html(&doc, doc.tree.root().id());
        // noscript should remain since normal.jpg is not a placeholder
        assert!(output.contains("noscript"));
    }

    #[test]
    fn handles_empty_src_placeholder() {
        let html_str = r#"<html><body>
            <img src="">
            <noscript><img src="real.jpg"></noscript>
        </body></html>"#;
        let mut doc = Html::parse_document(html_str);
        resolve_noscript_images(&mut doc);
        let output = dom::outer_html(&doc, doc.tree.root().id());
        assert!(output.contains(r#"src="real.jpg""#));
        assert!(!output.contains("noscript"));
    }

    #[test]
    fn promotes_noscript_img_to_next_sibling_placeholder() {
        let html_str = r#"<html><body>
            <noscript><img src="real.jpg"></noscript>
            <img src="" data-src="lazy.jpg">
        </body></html>"#;
        let mut doc = Html::parse_document(html_str);
        resolve_noscript_images(&mut doc);
        let output = dom::outer_html(&doc, doc.tree.root().id());
        assert!(output.contains(r#"src="real.jpg""#));
        assert!(!output.contains("noscript"));
    }

    #[test]
    fn a_picture_only_for_those_without_scripts_is_shown() {
        let resolved = |around: &str| {
            let page = around.replace(
                '*',
                r#"<noscript><img src="real.jpg" alt="Ink"></noscript>"#,
            );
            let mut doc = Html::parse_document(&page);
            resolve_noscript_images(&mut doc);
            dom::outer_html(&doc, doc.tree.root().id())
                .matches("real.jpg\"")
                .count()
        };
        for lazy in [
            "<figure><div>*</div></figure>",
            r#"<div class="lazy-image">*</div>"#,
            r#"<div><i class="lazy"></i>*</div>"#,
            "<picture>*</picture>",
        ] {
            assert_eq!(resolved(lazy), 1, "{lazy}");
            assert!(!resolved_keeps_noscript(lazy), "{lazy}");
        }
        for other in ["<div>*</div>", r#"<figure><img src="shown.jpg">*</figure>"#] {
            assert!(resolved_keeps_noscript(other), "{other}");
        }
    }

    fn resolved_keeps_noscript(around: &str) -> bool {
        let page = around.replace('*', r#"<noscript><img src="real.jpg"></noscript>"#);
        let mut doc = Html::parse_document(&page);
        resolve_noscript_images(&mut doc);
        dom::outer_html(&doc, doc.tree.root().id()).contains("noscript")
    }

    #[test]
    fn placeholder_src_detection() {
        assert!(is_missing(""));
        assert!(is_missing("#"));
        assert!(is_missing("about:blank"));
        assert!(is_missing(
            "data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw=="
        ));
        assert!(is_missing("data:image/svg+xml;base64,abc"));
        assert!(!is_missing("https://example.com/image.jpg"));
        assert!(!is_missing("/images/photo.png"));
    }
}
