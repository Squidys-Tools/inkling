//! What a page says of its article in schema.org's words: `packages/ingestion/src/json-ld.ts`.

use super::markup::Markup;
use super::{address, unique, words};
use crate::text::{read_json, trim};
use serde_json::Value;

const ARTICLES: [&str; 14] = [
    "AnalysisNewsArticle",
    "Article",
    "AskPublicNewsArticle",
    "BackgroundNewsArticle",
    "BlogPosting",
    "LiveBlogPosting",
    "NewsArticle",
    "OpinionNewsArticle",
    "ReportageNewsArticle",
    "Review",
    "ReviewNewsArticle",
    "ScholarlyArticle",
    "SocialMediaPosting",
    "TechArticle",
];

#[derive(Default)]
pub struct About {
    pub title: String,
    pub description: String,
    pub author: String,
    pub published: String,
    pub pictures: Vec<String>,
}

/// A block that cannot be read is left out: the others may still say something.
pub fn blocks(page: &Markup) -> Vec<Value> {
    page.all(r#"script[type="application/ld+json"]"#)
        .into_iter()
        .filter_map(|script| read_json(page.text(script).as_bytes()).ok())
        .collect()
}

pub fn type_names(kind: &Value) -> impl Iterator<Item = &str> {
    let kinds = kind
        .as_array()
        .map_or(std::slice::from_ref(kind), Vec::as_slice);
    kinds.iter().filter_map(Value::as_str).map(|kind| {
        kind.rsplit('/')
            .find(|part| !part.is_empty())
            .unwrap_or(kind)
    })
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn author(value: &Value) -> String {
    match value {
        Value::String(name) => name.clone(),
        Value::Array(values) => unique(values.iter().map(author).collect()).join(", "),
        Value::Object(_) => match trim(text(&value["name"])) {
            "" => {
                let names = ["givenName", "familyName"].map(|name| trim(text(&value[name])));
                trim(&names.join(" ")).to_string()
            }
            name => name.to_string(),
        },
        _ => String::new(),
    }
}

fn pictures(value: &Value, page_url: &str, found: &mut Vec<String>) {
    match value {
        Value::String(url) => found.extend(address(url, page_url)),
        Value::Array(values) => {
            for value in values {
                pictures(value, page_url, found);
            }
        }
        Value::Object(_) => pictures(&value["url"], page_url, found),
        _ => {}
    }
}

impl About {
    /// Fills in what is still missing.
    fn add(&mut self, node: &Value, page_url: &str) {
        let fill = |held: &mut String, value: String| {
            if held.is_empty() {
                *held = value;
            }
        };
        let either = |first: &str, second: &str| {
            let first = text(&node[first]);
            let given = if first.is_empty() {
                text(&node[second])
            } else {
                first
            };
            given.to_string()
        };
        fill(&mut self.title, words(&either("headline", "name")));
        fill(&mut self.description, words(text(&node["description"])));
        fill(&mut self.author, words(&author(&node["author"])));
        fill(&mut self.published, either("datePublished", "dateModified"));
        pictures(&node["image"], page_url, &mut self.pictures);
    }

    fn walk(&mut self, value: &Value, page_url: &str, depth: usize) {
        if depth > 100 {
            return;
        }
        if let Value::Array(values) = value {
            for value in values {
                self.walk(value, page_url, depth + 1);
            }
        } else if value.is_object() {
            if type_names(&value["@type"]).any(|name| ARTICLES.contains(&name)) {
                self.add(value, page_url);
            }
            for name in ["@graph", "mainEntityOfPage"] {
                self.walk(&value[name], page_url, depth + 1);
            }
        }
    }
}

/// Only what describes an article is read, never the comments that news sites keep beside it.
pub fn about(page: &Markup, page_url: &str) -> About {
    let mut about = About::default();
    for block in blocks(page) {
        about.walk(&block, page_url, 0);
    }
    about.pictures = unique(about.pictures);
    about
}
