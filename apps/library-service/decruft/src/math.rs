use ego_tree::NodeId;
use markup5ever::{Attribute, QualName, ns};
use scraper::{Html, Node};

use crate::dom;

/// Standardize math content from various renderers (`KaTeX`,
/// `MathJax`, `MathML`, Temml) into a uniform format with
/// `data-latex` attributes.
///
/// Each recognized math element is replaced by a `<math>` element
/// carrying `data-latex`, `display`, and `xmlns` attributes.
pub fn standardize_math(html: &mut Html, main_content: NodeId) {
    standardize_katex(html, main_content);
    standardize_temml(html, main_content);
    standardize_mathjax_v2(html, main_content);
    standardize_mathjax_v3(html, main_content);
    standardize_mathjax_svg(html, main_content);
    standardize_mathml(html, main_content);
    standardize_wikipedia_math(html, main_content);
    show_math_scripts(html, main_content);
}

/// `KaTeX`: `.katex` and `.katex-display` elements.
/// Extract LaTeX from `.katex-mathml annotation[encoding="..."]`.
fn standardize_katex(html: &mut Html, main_content: NodeId) {
    let selector = ".katex-display, .katex:not(.katex-display .katex)";
    let ids = select_within(html, main_content, selector);

    for id in ids {
        let is_block = dom::has_class(html, id, "katex-display");
        let latex = find_katex_latex(html, id);
        let Some(latex) = latex else { continue };
        replace_with_math_element(html, id, &latex, is_block);
    }
}

/// Temml: `.temml` elements — similar structure to `KaTeX`.
fn standardize_temml(html: &mut Html, main_content: NodeId) {
    let ids = select_within(html, main_content, ".temml");

    for id in ids {
        let is_block = dom::has_class(html, id, "temml-display");
        let latex = find_annotation_latex(html, id);
        let Some(latex) = latex else { continue };
        replace_with_math_element(html, id, &latex, is_block);
    }
}

/// `MathJax` v2: `.MathJax` and `.MathJax_Display` elements with
/// sibling `<script type="math/tex">`.
fn standardize_mathjax_v2(html: &mut Html, main_content: NodeId) {
    let ids = select_within(
        html,
        main_content,
        ".MathJax, .MathJax_Display, .MathJax_MathML",
    );

    for id in ids {
        let is_block = is_block_math(html, id);
        let latex = find_mathjax_v2_latex(html, id);
        let Some(latex) = latex else { continue };
        if let Some(script) = own_script(html, id) {
            dom::remove_node(html, script);
        }
        replace_with_math_element(html, id, &latex, is_block);
    }
}

/// `MathJax` v3: `mjx-container` elements.
/// Check `data-latex` attribute first, then inner scripts.
fn standardize_mathjax_v3(html: &mut Html, main_content: NodeId) {
    let ids = select_within(html, main_content, "mjx-container");

    for id in ids {
        let is_block = is_block_math(html, id);
        let latex = find_mathjax_v3_latex(html, id);
        let Some(latex) = latex else { continue };
        replace_with_math_element(html, id, &latex, is_block);
    }
}

/// `MathJax` SVG: `.MathJax_SVG` containers.
fn standardize_mathjax_svg(html: &mut Html, main_content: NodeId) {
    let ids = select_within(html, main_content, ".MathJax_SVG");

    for id in ids {
        let is_block = is_block_math(html, id);
        let latex = find_svg_latex(html, id);
        let Some(latex) = latex else { continue };
        replace_with_math_element(html, id, &latex, is_block);
    }
}

/// `MathML`: `<math>` elements. Add `data-latex` from `alttext` or
/// existing `data-latex`, preserving the `<math>` element.
fn standardize_mathml(html: &mut Html, main_content: NodeId) {
    let ids = select_within(html, main_content, "math:not([data-latex])");

    for id in ids {
        let latex = dom::get_attr(html, id, "alttext").or_else(|| find_annotation_latex(html, id));
        let Some(latex) = latex else { continue };
        dom::set_attr(html, id, "data-latex", &latex);
        if dom::get_attr(html, id, "xmlns").is_none() {
            dom::set_attr(html, id, "xmlns", "http://www.w3.org/1998/Math/MathML");
        }
    }
}

/// Wikipedia: `<math>` inside `.mwe-math-element` with `alttext`.
fn standardize_wikipedia_math(html: &mut Html, main_content: NodeId) {
    let ids = select_within(html, main_content, ".mwe-math-element math[alttext]");

    for id in ids {
        if dom::get_attr(html, id, "data-latex").is_some() {
            continue;
        }
        let Some(alttext) = dom::get_attr(html, id, "alttext") else {
            continue;
        };
        dom::set_attr(html, id, "data-latex", &alttext);
    }
    // The same formula again, for browsers that cannot show the first.
    for copy in select_within(html, main_content, ".mwe-math-element:has(math) img") {
        dom::remove_node(html, copy);
    }
}

/// Shows the formulas that wait for `MathJax`, and drops its previews.
fn show_math_scripts(html: &mut Html, main_content: NodeId) {
    let scripts = r#"script[type="math/tex"], script[type="math/tex; mode=display"]"#;
    for id in select_within(html, main_content, scripts) {
        let latex = dom::text_content(html, id).trim().to_string();
        let kind = dom::get_attr(html, id, "type").unwrap_or_default();
        if latex.is_empty() {
            dom::remove_node(html, id);
        } else {
            replace_with_math_element(html, id, &latex, kind.contains("display"));
        }
    }
    for id in select_within(html, main_content, ".MathJax_Preview") {
        dom::remove_node(html, id);
    }
}

/// The script that a rendered formula was made from, right after it or after
/// the element that sets it apart.
fn own_script(html: &Html, node_id: NodeId) -> Option<NodeId> {
    let is_script = |id: &NodeId| {
        let kind = dom::get_attr(html, *id, "type").unwrap_or_default();
        dom::is_tag(html, *id, "script") && kind.starts_with("math/tex")
    };
    let around = dom::parent_element(html, node_id).filter(|parent| {
        let classes = dom::get_attr(html, *parent, "class").unwrap_or_default();
        classes.contains("MathJax")
    });
    let after = [Some(node_id), around].into_iter().flatten();
    after
        .filter_map(|node| dom::next_element(html, node))
        .find(is_script)
}

// --- LaTeX extraction helpers ---

/// Find LaTeX in `KaTeX`'s `.katex-mathml annotation` element.
fn find_katex_latex(html: &Html, node_id: NodeId) -> Option<String> {
    let sel = r#".katex-mathml annotation[encoding="application/x-tex"]"#;
    let ann_ids = select_within(html, node_id, sel);
    for ann_id in ann_ids {
        let text = dom::text_content(html, ann_id);
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    // Fallback to any annotation
    find_annotation_latex(html, node_id)
}

/// Find LaTeX from `annotation[encoding="application/x-tex"]`.
fn find_annotation_latex(html: &Html, node_id: NodeId) -> Option<String> {
    let sel = r#"annotation[encoding="application/x-tex"]"#;
    let ann_ids = select_within(html, node_id, sel);
    for ann_id in ann_ids {
        let text = dom::text_content(html, ann_id);
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    None
}

/// Find LaTeX for `MathJax` v2: check sibling
/// `<script type="math/tex">` or `data-mathml` annotation.
fn find_mathjax_v2_latex(html: &Html, node_id: NodeId) -> Option<String> {
    // Check data-latex attribute first
    if let Some(latex) = dom::get_attr(html, node_id, "data-latex")
        && !latex.is_empty()
    {
        return Some(latex);
    }

    if let Some(script) = own_script(html, node_id) {
        let latex = dom::text_content(html, script).trim().to_string();
        if !latex.is_empty() {
            return Some(latex);
        }
    }

    // Check assistive MathML annotation
    find_annotation_latex(html, node_id)
}

/// Find LaTeX for `MathJax` v3 `mjx-container`.
fn find_mathjax_v3_latex(html: &Html, node_id: NodeId) -> Option<String> {
    // Prefer data-latex attribute
    if let Some(latex) = dom::get_attr(html, node_id, "data-latex")
        && !latex.is_empty()
    {
        return Some(latex);
    }

    // Check inner script[type="math/tex"]
    let scripts = select_within(
        html,
        node_id,
        r#"script[type="math/tex"], script[type="math/tex; mode=display"]"#,
    );
    for script_id in scripts {
        let text = dom::text_content(html, script_id);
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }

    // Check assistive MathML annotation
    find_annotation_latex(html, node_id)
}

/// Find LaTeX in `MathJax` SVG output (from title or annotation).
fn find_svg_latex(html: &Html, node_id: NodeId) -> Option<String> {
    if let Some(latex) = dom::get_attr(html, node_id, "data-latex")
        && !latex.is_empty()
    {
        return Some(latex);
    }
    // Check title elements inside SVG
    for title_id in dom::descendant_elements_by_tag(html, node_id, "title") {
        let text = dom::text_content(html, title_id);
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    find_annotation_latex(html, node_id)
}

// --- DOM manipulation helpers ---

/// Replace an element with a `<math>` element carrying `data-latex`.
/// Creates a new orphan `<math>` node, inserts it before the target,
/// then removes the target.
fn replace_with_math_element(html: &mut Html, node_id: NodeId, latex: &str, is_block: bool) {
    let tag = if is_block { "div" } else { "span" };
    let math_el = create_math_element(latex, tag);
    let new_id = html.tree.orphan(Node::Element(math_el)).id();

    // Add LaTeX as text content so word counting works
    let text_node = Node::Text(scraper::node::Text { text: latex.into() });
    let text_id = html.tree.orphan(text_node).id();
    if let Some(mut el_mut) = html.tree.get_mut(new_id) {
        el_mut.append_id(text_id);
    }

    // Insert replacement before the original, then remove original
    let Some(mut node_mut) = html.tree.get_mut(node_id) else {
        return;
    };
    node_mut.insert_id_before(new_id);
    node_mut.detach();
}

/// Build a `<span data-latex="...">` or `<div data-latex="...">` element.
fn create_math_element(latex: &str, tag: &str) -> scraper::node::Element {
    let name = QualName::new(None, ns!(), markup5ever::LocalName::from(tag));
    let attrs = vec![Attribute {
        name: QualName::new(None, ns!(), markup5ever::LocalName::from("data-latex")),
        value: latex.into(),
    }];
    scraper::node::Element::new(name, attrs)
}

/// Determine if a math element is block-level display.
fn is_block_math(html: &Html, node_id: NodeId) -> bool {
    // Check display attribute
    if let Some(display) = dom::get_attr(html, node_id, "display")
        && (display == "block" || display == "true")
    {
        return true;
    }

    // Check class names for display/block indicators
    if dom::has_class(html, node_id, "MathJax_Display") {
        return true;
    }

    // Check parent for display class
    if let Some(parent_id) = dom::parent_element(html, node_id)
        && (dom::has_class(html, parent_id, "MathJax_Display")
            || dom::has_class(html, parent_id, "katex-display"))
    {
        return true;
    }

    false
}

/// Select elements matching a CSS selector within `ancestor_id`
/// (including the ancestor itself).
fn select_within(html: &Html, ancestor_id: NodeId, selector: &str) -> Vec<NodeId> {
    let mut ids = dom::select_within(html, ancestor_id, selector);
    if dom::element_matches(html, ancestor_id, selector) && !ids.contains(&ancestor_id) {
        ids.insert(0, ancestor_id);
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_and_standardize(html_str: &str) -> String {
        let mut html = Html::parse_document(html_str);
        let root = html.tree.root().id();
        standardize_math(&mut html, root);
        dom::outer_html(&html, root)
    }

    #[test]
    fn each_formula_keeps_its_own_source() {
        let page = r#"<html><body><p>If <span class="MathJax_Preview">a</span><span class="MathJax">a</span><script type="math/tex">a^2</script>
            and <span class="MathJax">b</span><script type="math/tex">b^2</script>
            then <script type="math/tex">c^2</script></p>
            <div class="MathJax_Display"><span class="MathJax">d</span></div><script type="math/tex; mode=display">d^2</script></body></html>"#;
        let read = parse_and_standardize(page);
        for latex in ["a^2", "b^2", "c^2", "d^2"] {
            let own = format!(r#"data-latex="{latex}""#);
            assert_eq!(read.matches(&own).count(), 1, "{read}");
        }
        assert!(
            !read.contains("script") && !read.contains("Preview"),
            "{read}"
        );
    }

    #[test]
    fn katex_inline() {
        let input = r#"<html><body><span class="katex">
            <span class="katex-mathml">
                <math><semantics><annotation encoding="application/x-tex">x^2</annotation></semantics></math>
            </span>
            <span class="katex-html">rendered</span>
        </span></body></html>"#;
        let output = parse_and_standardize(input);
        assert!(output.contains(r#"data-latex="x^2""#));
        assert!(output.contains("<span"), "inline math uses <span>");
        assert!(!output.contains("katex-html"));
    }

    #[test]
    fn katex_display() {
        let input = r#"<html><body><span class="katex-display"><span class="katex">
            <span class="katex-mathml">
                <math><semantics><annotation encoding="application/x-tex">\sum_{i=0}^n</annotation></semantics></math>
            </span>
            <span class="katex-html">rendered</span>
        </span></span></body></html>"#;
        let output = parse_and_standardize(input);
        assert!(output.contains(r#"data-latex="\sum_{i=0}^n""#));
        assert!(output.contains("<div"), "display math uses <div>");
    }

    #[test]
    fn mathjax_v3_data_latex() {
        let input = r#"<html><body>
            <mjx-container data-latex="E=mc^2" display="true">
                <svg>...</svg>
            </mjx-container>
        </body></html>"#;
        let output = parse_and_standardize(input);
        assert!(output.contains(r#"data-latex="E=mc^2""#));
        assert!(
            output.contains("<div") || output.contains("<span"),
            "math replaced with span/div"
        );
    }

    #[test]
    fn mathml_alttext() {
        let input = r#"<html><body>
            <math alttext="x + y">
                <mi>x</mi><mo>+</mo><mi>y</mi>
            </math>
        </body></html>"#;
        let output = parse_and_standardize(input);
        assert!(output.contains(r#"data-latex="x + y""#));
        assert!(output.contains("<math"));
    }

    #[test]
    fn wikipedia_math() {
        let input = r#"<html><body>
            <span class="mwe-math-element">
                <math alttext="\alpha + \beta" xmlns="http://www.w3.org/1998/Math/MathML">
                    <mi>α</mi><mo>+</mo><mi>β</mi>
                </math>
                <img src="formula.svg" alt="\alpha + \beta">
            </span>
        </body></html>"#;
        let output = parse_and_standardize(input);
        assert!(
            output.contains(r#"data-latex="\alpha + \beta""#),
            "output: {output}"
        );
        assert!(!output.contains("<img"), "{output}");
    }

    #[test]
    fn mathjax_v2_with_script() {
        let input = r#"<html><body>
            <span class="MathJax">rendered</span>
            <script type="math/tex">f(x) = x^2</script>
        </body></html>"#;
        let output = parse_and_standardize(input);
        assert!(output.contains(r#"data-latex="f(x) = x^2""#));
        // Script should be cleaned up
        assert!(!output.contains(r#"type="math/tex""#));
    }

    #[test]
    fn mathjax_svg() {
        let input = r#"<html><body>
            <div class="MathJax_SVG">
                <svg><title>E=mc^2</title></svg>
            </div>
        </body></html>"#;
        let output = parse_and_standardize(input);
        assert!(output.contains(r#"data-latex="E=mc^2""#));
    }

    #[test]
    fn temml_inline() {
        let input = r#"<html><body><span class="temml">
            <math><semantics>
                <annotation encoding="application/x-tex">a + b</annotation>
            </semantics></math>
        </span></body></html>"#;
        let output = parse_and_standardize(input);
        assert!(output.contains(r#"data-latex="a + b""#));
    }

    #[test]
    fn no_math_is_noop() {
        let input = "<html><body><p>No math here</p></body></html>";
        let output = parse_and_standardize(input);
        assert!(output.contains("No math here"));
        assert!(!output.contains("data-latex"));
    }

    #[test]
    fn already_has_data_latex_on_math() {
        let input = r#"<html><body>
            <math data-latex="y = mx + b" display="inline">
                <mi>y</mi>
            </math>
        </body></html>"#;
        let output = parse_and_standardize(input);
        // Should not duplicate or remove the existing attribute
        assert!(output.contains(r#"data-latex="y = mx + b""#));
    }
}
