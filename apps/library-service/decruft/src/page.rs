//! A page while clutter is taken out of it.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use ego_tree::{NodeId, NodeRef};
use markup5ever::{LocalName, QualName, ns};
use scraper::node::{Element, Text};
use scraper::{ElementRef, Html, Node, Selector};

use crate::dom;
use crate::types::Removal;

/// The selector for a text written in this crate, parsed once.
pub fn css(selector: &'static str) -> &'static Selector {
    static PARSED: LazyLock<Mutex<HashMap<&'static str, &'static Selector>>> =
        LazyLock::new(Mutex::default);
    let mut parsed = PARSED.lock().unwrap_or_else(PoisonError::into_inner);
    parsed.entry(selector).or_insert_with(|| {
        Box::leak(Box::new(
            Selector::parse(selector).expect("a valid selector"),
        ))
    })
}

pub fn parent(element: ElementRef<'_>) -> Option<ElementRef<'_>> {
    element.parent().and_then(ElementRef::wrap)
}

pub fn next(element: ElementRef<'_>) -> Option<ElementRef<'_>> {
    element.next_siblings().find_map(ElementRef::wrap)
}

pub fn previous(element: ElementRef<'_>) -> Option<ElementRef<'_>> {
    element.prev_siblings().find_map(ElementRef::wrap)
}

/// An element and those around it, from the inside out.
pub fn with_ancestors(element: ElementRef<'_>) -> impl Iterator<Item = ElementRef<'_>> {
    std::iter::successors(Some(element), |element| parent(*element))
}

pub fn is_any(element: ElementRef<'_>, tags: &[&str]) -> bool {
    tags.contains(&element.value().name())
}

pub fn is_inside(element: ElementRef<'_>, tags: &[&str]) -> bool {
    with_ancestors(element).any(|element| is_any(element, tags))
}

pub fn has(element: ElementRef<'_>, selector: &'static str) -> bool {
    element.select(css(selector)).next().is_some()
}

pub fn count(element: ElementRef<'_>, tag: &str) -> usize {
    let elements = element.descendants().skip(1).filter_map(ElementRef::wrap);
    elements
        .filter(|element| element.value().name() == tag)
        .count()
}

pub fn raw_text(element: ElementRef<'_>) -> String {
    element.text().collect()
}

pub fn text(element: ElementRef<'_>) -> String {
    raw_text(element).trim().to_string()
}

pub fn words(element: ElementRef<'_>) -> usize {
    dom::count_words(&raw_text(element))
}

pub fn length(text: &str) -> usize {
    text.chars().count()
}

/// The share of an element's text that is in links.
#[expect(clippy::cast_precision_loss)]
pub fn link_share(element: ElementRef<'_>, text: &str) -> f64 {
    let links = element.select(css("a[href]"));
    let linked: usize = links.map(|link| length(raw_text(link).trim())).sum();
    linked as f64 / length(text).max(1) as f64
}

pub struct Page<'a> {
    pub html: &'a mut Html,
    pub main: NodeId,
    /// What was taken out and why, when someone wants to know.
    pub removals: Option<Vec<Removal>>,
}

impl Page<'_> {
    pub fn get(&self, node: NodeId) -> Option<ElementRef<'_>> {
        self.html.tree.get(node).and_then(ElementRef::wrap)
    }

    pub fn main(&self) -> Option<ElementRef<'_>> {
        self.get(self.main)
    }

    /// Elements inside of the content that match.
    pub fn find(&self, selector: &'static str) -> Vec<NodeId> {
        let main = self.main().into_iter();
        main.flat_map(|main| main.select(css(selector)))
            .map(|found| found.id())
            .collect()
    }

    /// The element, unless it went with one that was taken out of the content.
    pub fn still(&self, node: NodeId) -> Option<ElementRef<'_>> {
        self.get(node)
            .filter(|_| dom::is_ancestor(self.html, node, self.main))
    }

    /// Whether the content is this element or inside of it.
    pub fn holds_main(&self, node: NodeId) -> bool {
        node == self.main || dom::is_ancestor(self.html, self.main, node)
    }

    pub fn remove(&mut self, node: NodeId, reason: &str) {
        if self.removals.is_some() {
            let text = self.get(node).map(raw_text).unwrap_or_default();
            let words: Vec<_> = text.split_whitespace().take(16).collect();
            let removal = Removal {
                reason: reason.to_string(),
                text: words.join(" "),
            };
            self.removals.get_or_insert_default().push(removal);
        }
        dom::remove_node(self.html, node);
    }

    pub fn create(&mut self, tag: &str) -> NodeId {
        let name = QualName::new(None, ns!(html), LocalName::from(tag));
        let element = Element::new(name, Vec::new());
        self.html.tree.orphan(Node::Element(element)).id()
    }

    pub fn rename(&mut self, node: NodeId, tag: &str) {
        dom::rename(self.html, node, tag);
    }

    /// Puts what an element holds in its place.
    pub fn unwrap(&mut self, node: NodeId) {
        let Some(element) = self.html.tree.get(node) else {
            return;
        };
        let children: Vec<_> = element.children().map(|child| child.id()).collect();
        if let Some(mut element) = self.html.tree.get_mut(node) {
            for child in children {
                element.insert_id_before(child);
            }
            element.detach();
        }
    }

    pub fn wrap(&mut self, node: NodeId, tag: &str) {
        let wrapper = self.create(tag);
        self.replace(node, wrapper);
        self.set_children(wrapper, &[node]);
    }

    pub fn replace(&mut self, node: NodeId, with: NodeId) {
        // The new node may be inside of the old one.
        dom::remove_node(self.html, with);
        if let Some(mut node) = self.html.tree.get_mut(node) {
            node.insert_id_before(with);
            node.detach();
        }
    }

    /// Lets an element hold only these.
    pub fn set_children(&mut self, node: NodeId, children: &[NodeId]) {
        for child in children {
            dom::remove_node(self.html, *child);
        }
        if let Some(mut node) = self.html.tree.get_mut(node) {
            while let Some(mut child) = node.first_child() {
                child.detach();
            }
            for child in children {
                node.append_id(*child);
            }
        }
    }

    pub fn take_children(&mut self, node: NodeId, from: NodeId) {
        if let Some(mut node) = self.html.tree.get_mut(node) {
            node.reparent_from_id_append(from);
        }
    }

    fn create_text(&mut self, text: &str) -> NodeId {
        let text = Text { text: text.into() };
        self.html.tree.orphan(Node::Text(text)).id()
    }

    pub fn append_text(&mut self, node: NodeId, text: &str) {
        let text = self.create_text(text);
        if let Some(mut node) = self.html.tree.get_mut(node) {
            node.append_id(text);
        }
    }

    pub fn insert_text_before(&mut self, node: NodeId, text: &str) {
        let text = self.create_text(text);
        if let Some(mut node) = self.html.tree.get_mut(node) {
            node.insert_id_before(text);
        }
    }

    pub fn insert_text_after(&mut self, node: NodeId, text: &str) {
        let text = self.create_text(text);
        if let Some(mut node) = self.html.tree.get_mut(node) {
            node.insert_id_after(text);
        }
    }

    pub fn change_text(&mut self, node: Option<NodeId>, change: impl FnOnce(&str) -> String) {
        if let Some(mut node) = node.and_then(|node| self.html.tree.get_mut(node))
            && let Node::Text(text) = node.value()
        {
            text.text = change(&text.text).into();
        }
    }

    /// Makes one text of those that stand next to each other inside of a node.
    pub fn join_texts(&mut self, node: NodeId) {
        let Some(root) = self.html.tree.get(node) else {
            return;
        };
        let is_text = |node: &NodeRef<'_, Node>| node.value().is_text();
        let mut runs = Vec::new();
        for first in root.descendants().filter(is_text) {
            if first.prev_sibling().is_some_and(|before| is_text(&before)) {
                continue;
            }
            let after = first.next_siblings().take_while(is_text);
            let after: Vec<_> = after.map(|text| text.id()).collect();
            if !after.is_empty() {
                runs.push((first.id(), after));
            }
        }
        for (first, rest) in runs {
            for text in rest {
                let node = self.html.tree.get(text);
                let more = node.and_then(|node| node.value().as_text());
                let more = more.map(|text| text.to_string()).unwrap_or_default();
                self.change_text(Some(first), |text| format!("{text}{more}"));
                dom::remove_node(self.html, text);
            }
        }
    }
}
