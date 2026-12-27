//! A page's elements, named by where they sit in it so that they can be changed while walked.

use ego_tree::{NodeId, NodeRef};
use html5ever::tendril::TendrilSink;
use html5ever::tree_builder::TreeBuilderOpts;
use html5ever::{ns, parse_document, LocalName, ParseOpts, QualName};
use scraper::node::Element;
use scraper::{ElementRef, Html, HtmlTreeSink, Node, Selector};

pub struct Markup {
    html: Html,
}

impl Markup {
    /// Scripts do not run here, so what `<noscript>` holds is part of the page.
    pub fn parse(html: &str) -> Self {
        let options = ParseOpts {
            tree_builder: TreeBuilderOpts {
                scripting_enabled: false,
                ..TreeBuilderOpts::default()
            },
            ..ParseOpts::default()
        };
        let sink = HtmlTreeSink::new(Html::new_document());
        Self {
            html: parse_document(sink, options).one(html),
        }
    }

    /// What `selector` finds, in the page's order.
    pub fn all(&self, selector: &str) -> Vec<NodeId> {
        self.find(selector, self.html.root_element())
    }

    pub fn all_in(&self, node: NodeId, selector: &str) -> Vec<NodeId> {
        let within = self.element_ref(node);
        within.map_or_else(Vec::new, |within| self.find(selector, within))
    }

    fn find(&self, selector: &str, within: ElementRef<'_>) -> Vec<NodeId> {
        let selector = Selector::parse(selector).expect("a valid selector");
        within.select(&selector).map(|found| found.id()).collect()
    }

    pub fn first(&self, selector: &str) -> Option<NodeId> {
        self.first_in(self.html.root_element().id(), selector)
    }

    pub fn first_in(&self, node: NodeId, selector: &str) -> Option<NodeId> {
        let selector = Selector::parse(selector).expect("a valid selector");
        let found = self.element_ref(node)?.select(&selector).next()?;
        Some(found.id())
    }

    pub fn body(&self) -> Option<NodeId> {
        self.first("body")
    }

    fn node(&self, node: NodeId) -> Option<NodeRef<'_, Node>> {
        self.html.tree.get(node)
    }

    fn element_ref(&self, node: NodeId) -> Option<ElementRef<'_>> {
        self.node(node).and_then(ElementRef::wrap)
    }

    fn element_mut(&mut self, node: NodeId, change: impl FnOnce(&mut Element)) {
        if let Some(mut node) = self.html.tree.get_mut(node) {
            if let Node::Element(element) = node.value() {
                change(element);
            }
        }
    }

    pub fn tag(&self, node: NodeId) -> &str {
        self.element_ref(node)
            .map_or("", |element| element.value().name())
    }

    pub fn attribute(&self, node: NodeId, name: &str) -> Option<&str> {
        self.element_ref(node)?.attr(name)
    }

    pub fn set_attribute(&mut self, node: NodeId, name: &str, value: &str) {
        self.element_mut(node, |element| {
            let name = QualName::new(None, ns!(), LocalName::from(name));
            element.attrs.insert(name, value.into());
        });
    }

    pub fn remove_attributes(&mut self, node: NodeId, which: impl Fn(&str) -> bool) {
        self.element_mut(node, |element| {
            element.attrs.retain(|name, _| !which(&name.local));
        });
    }

    pub fn rename(&mut self, node: NodeId, tag: &str) {
        self.element_mut(node, |element| element.name.local = LocalName::from(tag));
    }

    pub fn text(&self, node: NodeId) -> String {
        let element = self.element_ref(node);
        element.map_or_else(String::new, |element| element.text().collect())
    }

    /// The text with every run of space as one, as `normalizeText` in `url.ts` has it.
    pub fn words(&self, node: NodeId) -> String {
        super::words(&self.text(node))
    }

    pub fn inner_html(&self, node: NodeId) -> String {
        self.element_ref(node)
            .map_or_else(String::new, |element| element.inner_html())
    }

    pub fn html(&self) -> String {
        self.html.html()
    }

    pub fn parent(&self, node: NodeId) -> Option<NodeId> {
        let parent = self.node(node)?.parent().and_then(ElementRef::wrap)?;
        Some(parent.id())
    }

    pub fn is_within(&self, node: NodeId, tags: &[&str]) -> bool {
        self.node(node).is_some_and(|node| {
            node.ancestors()
                .filter_map(ElementRef::wrap)
                .any(|above| tags.contains(&above.value().name()))
        })
    }

    pub fn next(&self, node: NodeId) -> Option<NodeId> {
        let next = self.node(node)?.next_siblings().find_map(ElementRef::wrap);
        next.map(|next| next.id())
    }

    pub fn remove(&mut self, node: NodeId) {
        if let Some(mut node) = self.html.tree.get_mut(node) {
            node.detach();
        }
    }

    /// Leaves what an element holds where the element was.
    pub fn unwrap(&mut self, node: NodeId) {
        let held: Vec<_> = self.node(node).map_or_else(Vec::new, |node| {
            node.children().map(|child| child.id()).collect()
        });
        if let Some(mut node) = self.html.tree.get_mut(node) {
            for child in held {
                node.insert_id_before(child);
            }
            node.detach();
        }
    }

    pub fn replace_with_text(&mut self, node: NodeId, tag: &str, class: &str, text: &str) {
        let name = QualName::new(None, ns!(html), LocalName::from(tag));
        let element = Element::new(name, Vec::new());
        let Some(mut old) = self.html.tree.get_mut(node) else {
            return;
        };
        let mut new = old.insert_before(Node::Element(element));
        new.append(Node::Text(scraper::node::Text { text: text.into() }));
        let new = new.id();
        old.detach();
        self.set_attribute(new, "class", class);
    }
}
