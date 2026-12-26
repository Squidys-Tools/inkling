use ego_tree::NodeId;
use scraper::{Html, Node};

use crate::dom;

/// Allowed attributes to preserve on elements.
const ALLOWED_ATTRIBUTES: &[&str] = &[
    "accent",
    "accentunder",
    "align",
    "alt",
    "allow",
    "allowfullscreen",
    "aria-label",
    "checked",
    "colspan",
    "columnalign",
    "columnlines",
    "columnspacing",
    "columnspan",
    "controls",
    "data-callout",
    "data-callout-fold",
    "data-callout-title",
    "data-lang",
    "data-latex",
    "data-mjx-texclass",
    "data-src",
    "data-srcset",
    "depth",
    "dir",
    "display",
    "displaystyle",
    "fence",
    "frame",
    "frameborder",
    "framespacing",
    "headers",
    "height",
    "href",
    "kind",
    "label",
    "lang",
    "linethickness",
    "lspace",
    "mathsize",
    "mathvariant",
    "maxsize",
    "minsize",
    "movablelimits",
    "notation",
    "poster",
    "role",
    "rowalign",
    "rowlines",
    "rowspacing",
    "rowspan",
    "rspace",
    "scriptlevel",
    "separator",
    "src",
    "srclang",
    "srcset",
    "stretchy",
    "symmetric",
    "title",
    "type",
    "voffset",
    "width",
    "xmlns",
];

/// Unsafe elements to strip entirely.
const UNSAFE_ELEMENTS: &[&str] = &["frame", "frameset", "object", "embed", "applet", "base"];

/// URL attributes that should not contain script URIs.
const URL_ATTRS: &[&str] = &["href", "src", "action", "formaction"];

/// Whether an `id` or a `class` is one that this crate gave.
fn is_own_name(tag: &str, name: &str, value: &str) -> bool {
    match name {
        "id" => value.starts_with("fnref:") || value.starts_with("fn:") || value == "footnotes",
        "class" => {
            tag == "code" && value.starts_with("language-")
                || matches!(value, "footnote" | "footnote-backref")
                || value == "callout"
                || value.starts_with("callout-")
        }
        _ => false,
    }
}

/// Remove non-allowed attributes from all elements. The names that
/// extractors give are all kept.
pub fn clean_attributes(html: &mut Html, main_content: NodeId, are_names_ours: bool) {
    let mut elements = vec![main_content];
    elements.extend(dom::all_descendant_elements(html, main_content));
    for node_id in elements {
        let Some(node_ref) = html.tree.get(node_id) else {
            continue;
        };
        let Node::Element(el) = node_ref.value() else {
            continue;
        };

        let tag = el.name.local.as_ref().to_string();
        let is_svg_related = matches!(
            tag.as_str(),
            "svg"
                | "path"
                | "circle"
                | "rect"
                | "line"
                | "polygon"
                | "polyline"
                | "g"
                | "defs"
                | "use"
                | "mask"
                | "ellipse"
                | "stop"
                | "pattern"
                | "text"
                | "tspan"
                | "clippath"
                | "lineargradient"
                | "radialgradient"
                | "filter"
                | "fegaussianblur"
                | "feoffset"
                | "feblend"
                | "marker"
                | "symbol"
                | "image"
                | "foreignobject"
                | "desc"
                | "metadata"
                | "style"
        ) || is_inside_svg(html, node_id);

        if is_svg_related {
            continue;
        }

        let Some(mut node_mut) = html.tree.get_mut(node_id) else {
            continue;
        };
        let Node::Element(el) = node_mut.value() else {
            continue;
        };
        el.attrs.retain(|name, value| {
            let name = name.local.as_ref();
            ALLOWED_ATTRIBUTES.contains(&name)
                || matches!(
                    (tag.as_str(), name),
                    ("ol", "start" | "reversed") | ("li", "value")
                )
                || are_names_ours && matches!(name, "id" | "class")
                || is_own_name(&tag, name, value)
        });
    }
}

/// Strip unsafe elements and dangerous attributes from the document.
/// Removes frames, embeds, applets, event handlers, and script URIs.
pub fn strip_unsafe_elements(html: &mut Html) {
    remove_unsafe_tags(html);
    remove_dangerous_attributes(html);
}

/// Remove elements that should never appear in sanitized output.
fn remove_unsafe_tags(html: &mut Html) {
    let mut to_remove = Vec::new();
    for tag in UNSAFE_ELEMENTS {
        let ids = dom::select_ids(html, tag);
        to_remove.extend(ids);
    }
    for id in to_remove {
        dom::remove_node(html, id);
    }
}

/// Remove event handler attributes, srcdoc, and script URIs.
fn remove_dangerous_attributes(html: &mut Html) {
    let all = dom::all_descendant_elements(html, html.tree.root().id());
    for node_id in all {
        let is_svg_child = is_inside_svg(html, node_id);
        let Some(mut node_mut) = html.tree.get_mut(node_id) else {
            continue;
        };
        let Node::Element(el) = node_mut.value() else {
            continue;
        };

        // Preserve <style> inside <svg>
        if is_svg_child && el.name.local.as_ref() == "style" {
            continue;
        }

        el.attrs.retain(|name, value| {
            let n = name.local.as_ref();

            // Remove on* event handlers
            if n.starts_with("on") {
                return false;
            }

            // Remove srcdoc
            if n == "srcdoc" {
                return false;
            }

            // Check URL attrs for script URIs
            if URL_ATTRS.contains(&n) && is_dangerous_uri(value) {
                return false;
            }

            true
        });

        // Filter dangerous URIs from srcset/data-srcset values
        for (name, value) in &mut el.attrs {
            let n = name.local.as_ref();
            if n == "srcset" || n == "data-srcset" {
                let candidates = split_srcset_candidates(value);
                let safe: Vec<&str> = candidates
                    .into_iter()
                    .filter(|entry| {
                        let url = entry.split_whitespace().next().unwrap_or("");
                        !is_dangerous_uri(url)
                    })
                    .collect();
                *value = safe.join(",").into();
            }
        }
    }
}

/// Check whether a URI is dangerous (script execution or embedded HTML).
///
/// Blocks `javascript:` URIs and `data:` URIs except safe raster image
/// types. SVG data URIs are rejected because SVG can contain `<script>`.
pub fn is_dangerous_uri(value: &str) -> bool {
    let trimmed = value.to_ascii_lowercase();
    let trimmed = trimmed.trim();
    if trimmed.starts_with("javascript:") {
        return true;
    }
    if let Some(data_uri) = trimmed.strip_prefix("data:") {
        // Extract the MIME essence type (before any ;params or ,payload)
        let media_type = data_uri.split(',').next().unwrap_or("").trim();
        let essence = media_type.split(';').next().unwrap_or("").trim();
        let safe = matches!(
            essence,
            "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/avif"
        );
        return !safe;
    }
    false
}

/// Check whether a node is inside an `<svg>` ancestor.
fn is_inside_svg(html: &Html, node_id: NodeId) -> bool {
    let mut current = node_id;
    loop {
        let Some(node_ref) = html.tree.get(current) else {
            return false;
        };
        let Some(parent) = node_ref.parent() else {
            return false;
        };
        if let Node::Element(el) = parent.value()
            && el.name.local.as_ref() == "svg"
        {
            return true;
        }
        current = parent.id();
    }
}

/// Resolve relative URLs to absolute using the base URL.
/// Falls back to `<base href>` if `base_url` is empty or invalid.
pub fn resolve_urls(html: &mut Html, main_content: NodeId, base_url: &str) {
    let base = resolve_base_url(html, base_url);
    let Some(base) = base else {
        return;
    };

    let attrs_to_resolve = [
        ("a", "href"),
        ("img", "src"),
        ("img", "srcset"),
        ("video", "poster"),
        ("source", "src"),
        ("source", "srcset"),
        ("iframe", "src"),
    ];

    for (tag, attr) in &attrs_to_resolve {
        let elements = dom::descendant_elements_by_tag(html, main_content, tag);
        for node_id in elements {
            resolve_single_attr(html, node_id, &base, attr);
        }
    }
}

/// Determine the base URL: prefer the provided URL, fall back to
/// `<base href>` in the document.
fn resolve_base_url(html: &Html, base_url: &str) -> Option<url::Url> {
    if let Ok(parsed) = url::Url::parse(base_url) {
        return Some(parsed);
    }

    // Fall back to <base href> in the document
    let base_ids = dom::select_ids(html, "base[href]");
    for id in base_ids {
        if let Some(href) = dom::get_attr(html, id, "href")
            && let Ok(parsed) = url::Url::parse(&href)
        {
            return Some(parsed);
        }
    }

    None
}

/// Resolve a single URL attribute on a node.
fn resolve_single_attr(html: &mut Html, node_id: NodeId, base: &url::Url, attr: &str) {
    let Some(val) = dom::get_attr(html, node_id, attr) else {
        return;
    };
    // srcset values are comma-separated lists; individual entries may
    // mix absolute and relative URLs, so always dispatch to the
    // dedicated parser instead of short-circuiting on the first entry.
    if attr == "srcset" {
        resolve_srcset(html, node_id, base);
        return;
    }
    // A link inside of the page stays one.
    if val.starts_with('#') {
        return;
    }
    if val.starts_with("http://") || val.starts_with("https://") || val.starts_with("//") {
        return;
    }
    let Ok(resolved) = base.join(&val) else {
        return;
    };
    dom::set_attr(html, node_id, attr, resolved.as_ref());
}

fn resolve_srcset(html: &mut Html, node_id: NodeId, base: &url::Url) {
    let Some(val) = dom::get_attr(html, node_id, "srcset") else {
        return;
    };
    let mut parts = Vec::new();
    for entry in split_srcset_candidates(&val) {
        let trimmed = entry.trim();
        let mut tokens = trimmed.split_whitespace();
        let Some(url_part) = tokens.next() else {
            continue;
        };
        let descriptor: String = tokens.collect::<Vec<_>>().join(" ");
        if is_dangerous_uri(url_part) {
            continue;
        }
        let resolved = if url_part.starts_with("http://") || url_part.starts_with("https://") {
            url_part.to_string()
        } else {
            base.join(url_part)
                .map_or_else(|_| url_part.to_string(), |u| u.to_string())
        };
        if descriptor.is_empty() {
            parts.push(resolved);
        } else {
            parts.push(format!("{resolved} {descriptor}"));
        }
    }
    let new_val = parts.join(", ");
    dom::set_attr(html, node_id, "srcset", &new_val);
}

/// Split srcset into candidates without breaking data URIs.
///
/// Data URIs contain commas (separating metadata from payload), so a
/// naive `split(',')` corrupts them. This splits on commas that follow
/// a whitespace+descriptor pattern or appear between non-data URLs.
fn split_srcset_candidates(srcset: &str) -> Vec<&str> {
    let mut candidates = Vec::new();
    let mut start = 0;
    let mut i = 0;
    let bytes = srcset.as_bytes();

    while i < bytes.len() {
        if bytes[i] == b',' {
            // Check if we're inside a data URI by looking at the
            // candidate so far. If it starts with "data:" and we
            // haven't seen a descriptor (like "1x", "2w") after
            // whitespace, the comma is part of the data URI.
            let candidate = srcset[start..i].trim();
            let has_descriptor = candidate
                .rsplit_once(char::is_whitespace)
                .is_some_and(|(_, desc)| desc.ends_with('x') || desc.ends_with('w'));
            let is_data_uri = candidate
                .split_whitespace()
                .next()
                .is_some_and(|url| url.starts_with("data:"));

            if is_data_uri && !has_descriptor {
                // Comma is inside the data URI payload — skip
                i += 1;
                continue;
            }
            candidates.push(&srcset[start..i]);
            start = i + 1;
        }
        i += 1;
    }
    if start < srcset.len() {
        candidates.push(&srcset[start..]);
    }
    candidates
}

/// Parse an HTML string, strip unsafe elements and attributes, then
/// serialize back. Used to sanitize content that bypasses the normal
/// DOM pipeline (e.g. schema.org fallback text).
#[must_use]
pub fn sanitize_html_string(html_str: &str) -> String {
    let mut html = Html::parse_fragment(html_str);
    strip_unsafe_elements(&mut html);
    dom::inner_html(&html, html.tree.root().id())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_source_srcset() {
        let html_str = r#"<html><body>
            <picture>
                <source srcset="/small.jpg 1x, /large.jpg 2x">
                <img src="/fallback.jpg">
            </picture>
        </body></html>"#;
        let mut doc = Html::parse_document(html_str);
        let body_ids = dom::select_ids(&doc, "body");
        let body = body_ids[0];
        resolve_urls(&mut doc, body, "https://example.com");
        let output = dom::outer_html(&doc, body);
        assert!(output.contains("https://example.com/small.jpg 1x"));
        assert!(output.contains("https://example.com/large.jpg 2x"));
        assert!(output.contains("https://example.com/fallback.jpg"));
    }

    #[test]
    fn resolve_mixed_srcset() {
        let html_str = r#"<html><body>
            <img srcset="https://cdn.example.com/abs.jpg 1x, /relative.jpg 2x">
        </body></html>"#;
        let mut doc = Html::parse_document(html_str);
        let body_ids = dom::select_ids(&doc, "body");
        let body = body_ids[0];
        resolve_urls(&mut doc, body, "https://example.com");
        let output = dom::outer_html(&doc, body);
        assert!(output.contains("https://cdn.example.com/abs.jpg 1x"));
        assert!(output.contains("https://example.com/relative.jpg 2x"));
    }

    // ── strip_unsafe_elements ───────────────────────────────────────

    #[test]
    fn strip_removes_frame_and_frameset() {
        let mut doc = Html::parse_document(
            "<html><body><frame src=\"x.html\"><frameset><frame src=\"y.html\"></frameset><p>keep</p></body></html>",
        );
        strip_unsafe_elements(&mut doc);
        let out = dom::outer_html(&doc, doc.tree.root().id());
        assert!(!out.contains("<frame"));
        assert!(!out.contains("<frameset"));
        assert!(out.contains("keep"));
    }

    #[test]
    fn strip_removes_event_handler_attributes() {
        let mut doc = Html::parse_document(
            r#"<html><body><div onclick="evil()" onerror="bad()">text</div></body></html>"#,
        );
        strip_unsafe_elements(&mut doc);
        let out = dom::outer_html(&doc, doc.tree.root().id());
        assert!(!out.contains("onclick"));
        assert!(!out.contains("onerror"));
        assert!(out.contains("text"));
    }

    #[test]
    fn strip_removes_javascript_uri_from_href() {
        let mut doc = Html::parse_document(
            r#"<html><body><a href="javascript:alert(1)">link</a></body></html>"#,
        );
        strip_unsafe_elements(&mut doc);
        let out = dom::outer_html(&doc, doc.tree.root().id());
        assert!(!out.contains("javascript:"));
    }

    #[test]
    fn strip_removes_data_text_html_from_src() {
        let mut doc = Html::parse_document(
            r#"<html><body><img src="data:text/html,<script>alert(1)</script>"></body></html>"#,
        );
        strip_unsafe_elements(&mut doc);
        let out = dom::outer_html(&doc, doc.tree.root().id());
        assert!(!out.contains("data:text/html"));
    }

    #[test]
    fn strip_removes_srcdoc_from_iframes() {
        let mut doc = Html::parse_document(
            r#"<html><body><iframe srcdoc="<script>x</script>"></iframe></body></html>"#,
        );
        strip_unsafe_elements(&mut doc);
        let out = dom::outer_html(&doc, doc.tree.root().id());
        assert!(!out.contains("srcdoc"));
    }

    #[test]
    fn strip_preserves_style_inside_svg() {
        let mut doc = Html::parse_document(
            r"<html><body><svg><style>.cls{fill:red}</style><rect/></svg></body></html>",
        );
        strip_unsafe_elements(&mut doc);
        let out = dom::outer_html(&doc, doc.tree.root().id());
        assert!(out.contains("<style>"));
    }

    #[test]
    fn strip_removes_object_embed_applet() {
        let mut doc = Html::parse_document(
            r#"<html><body>
            <object data="x.swf"></object>
            <embed src="y.swf">
            <applet code="z.class"></applet>
            <p>safe</p>
            </body></html>"#,
        );
        strip_unsafe_elements(&mut doc);
        let out = dom::outer_html(&doc, doc.tree.root().id());
        assert!(!out.contains("<object"));
        assert!(!out.contains("<embed"));
        assert!(!out.contains("<applet"));
        assert!(out.contains("safe"));
    }

    // ── is_dangerous_uri / data: URI filtering ─────────────────────

    #[test]
    fn dangerous_uri_blocks_javascript() {
        assert!(is_dangerous_uri("javascript:alert(1)"));
        assert!(is_dangerous_uri("  JavaScript:void(0)  "));
    }

    #[test]
    fn dangerous_uri_blocks_data_text_types() {
        assert!(is_dangerous_uri("data:text/html,<script>x</script>"));
        assert!(is_dangerous_uri("data:text/javascript,alert(1)"));
        assert!(is_dangerous_uri("data:application/javascript,x"));
    }

    #[test]
    fn dangerous_uri_allows_raster_images() {
        assert!(!is_dangerous_uri("data:image/png;base64,iVBOR"));
        assert!(!is_dangerous_uri("data:image/jpeg;base64,/9j/4"));
        assert!(!is_dangerous_uri("data:image/gif;base64,R0lGO"));
        assert!(!is_dangerous_uri("data:image/webp;base64,UklG"));
        assert!(!is_dangerous_uri("data:image/avif;base64,AAAA"));
    }

    #[test]
    fn dangerous_uri_blocks_svg_data_uri() {
        assert!(is_dangerous_uri("data:image/svg+xml;utf8,<svg/>"));
        assert!(is_dangerous_uri("data:image/svg+xml;charset=utf-8,<svg/>"));
        assert!(is_dangerous_uri("data:image/svg+xml;base64,PHN2Zz4="));
    }

    #[test]
    fn dangerous_uri_blocks_other_data_types() {
        assert!(is_dangerous_uri("data:application/pdf,x"));
        assert!(is_dangerous_uri("data:,arbitrary"));
    }

    #[test]
    fn dangerous_uri_allows_normal_urls() {
        assert!(!is_dangerous_uri("https://example.com"));
        assert!(!is_dangerous_uri("/relative/path"));
        assert!(!is_dangerous_uri(""));
    }

    #[test]
    fn strip_removes_dangerous_data_uri_from_src() {
        let mut doc = Html::parse_document(
            r#"<html><body><img src="data:text/javascript,alert(1)"></body></html>"#,
        );
        strip_unsafe_elements(&mut doc);
        let out = dom::outer_html(&doc, doc.tree.root().id());
        assert!(!out.contains("data:text/javascript"));
    }

    #[test]
    fn strip_preserves_data_image_in_src() {
        let mut doc = Html::parse_document(
            r#"<html><body><img src="data:image/gif;base64,R0lGODlh"></body></html>"#,
        );
        strip_unsafe_elements(&mut doc);
        let out = dom::outer_html(&doc, doc.tree.root().id());
        assert!(out.contains("data:image/gif"));
    }

    #[test]
    fn srcset_filters_dangerous_uris() {
        let html_str = r#"<html><body>
            <img srcset="javascript:alert(1) 1x, /safe.jpg 2x">
        </body></html>"#;
        let mut doc = Html::parse_document(html_str);
        let body_ids = dom::select_ids(&doc, "body");
        let body = body_ids[0];
        resolve_urls(&mut doc, body, "https://example.com");
        let out = dom::outer_html(&doc, body);
        assert!(!out.contains("javascript:"));
        assert!(out.contains("https://example.com/safe.jpg 2x"));
    }

    #[test]
    fn strip_sanitizes_srcset_without_url_resolution() {
        // Verifies that strip_unsafe_elements (used by sanitize_html_string)
        // filters dangerous srcset entries even without resolve_urls.
        let mut doc = Html::parse_document(
            r#"<html><body><img srcset="javascript:x 1x, /safe.jpg 2x"></body></html>"#,
        );
        strip_unsafe_elements(&mut doc);
        let out = dom::outer_html(&doc, doc.tree.root().id());
        assert!(!out.contains("javascript:"));
        assert!(out.contains("/safe.jpg 2x"));
    }

    #[test]
    fn strip_blocks_svg_data_uri_in_src() {
        let mut doc = Html::parse_document(
            r#"<html><body><img src="data:image/svg+xml;utf8,<svg><script>alert(1)</script></svg>"></body></html>"#,
        );
        strip_unsafe_elements(&mut doc);
        let out = dom::outer_html(&doc, doc.tree.root().id());
        assert!(!out.contains("data:image/svg+xml"));
    }

    // ── split_srcset_candidates ────────────────────────────────────

    #[test]
    fn split_srcset_simple() {
        let result = split_srcset_candidates("/a.jpg 1x, /b.jpg 2x");
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn split_srcset_preserves_data_uri() {
        let srcset = "data:image/gif;base64,R0lGODlh 1x, /fallback.jpg 2x";
        let result = split_srcset_candidates(srcset);
        assert_eq!(result.len(), 2);
        assert!(result[0].trim().starts_with("data:image/gif"));
        assert!(result[1].trim().contains("fallback.jpg"));
    }
}
