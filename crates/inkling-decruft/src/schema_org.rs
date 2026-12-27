use scraper::{Html, Selector};
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SchemaOrgMeta {
    pub headline: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub date_published: Option<String>,
    pub image: Option<String>,
    pub isbn: Option<String>,
}

/// Extracts structured fields from `<script type="application/ld+json">` blocks.
#[must_use]
pub fn extract_schema_org(doc: &Html) -> SchemaOrgMeta {
    let mut out = SchemaOrgMeta::default();
    let Ok(sel) = Selector::parse("script[type='application/ld+json']") else {
        return out;
    };
    for script in doc.select(&sel) {
        let raw: String = script.text().collect();
        let Ok(value) = serde_json::from_str::<Value>(raw.trim()) else {
            continue;
        };
        collect_value(&value, &mut out);
    }
    out
}

fn collect_value(val: &Value, out: &mut SchemaOrgMeta) {
    match val {
        Value::Array(items) => {
            for item in items {
                collect_value(item, out);
            }
        }
        Value::Object(map) => {
            if let Some(graph) = map.get("@graph") {
                collect_value(graph, out);
            }
            if out.headline.is_none() {
                out.headline =
                    str_field(map.get("headline")).or_else(|| str_field(map.get("name")));
            }
            if out.description.is_none() {
                out.description = str_field(map.get("description"));
            }
            if out.date_published.is_none() {
                out.date_published = str_field(map.get("datePublished"));
            }
            if out.isbn.is_none() {
                out.isbn = str_field(map.get("isbn"));
            }
            if out.author.is_none() {
                out.author = extract_author(map.get("author"));
            }
            if out.image.is_none() {
                out.image = extract_image(map.get("image"));
            }
        }
        _ => {}
    }
}

fn str_field(val: Option<&Value>) -> Option<String> {
    let s = val?.as_str()?.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

fn extract_author(val: Option<&Value>) -> Option<String> {
    match val? {
        Value::String(s) => (!s.trim().is_empty()).then(|| s.trim().to_owned()),
        Value::Object(map) => str_field(map.get("name")),
        Value::Array(arr) => arr.iter().find_map(|item| extract_author(Some(item))),
        _ => None,
    }
}

fn extract_image(val: Option<&Value>) -> Option<String> {
    match val? {
        Value::String(s) => (!s.trim().is_empty()).then(|| s.trim().to_owned()),
        Value::Object(map) => str_field(map.get("url")),
        Value::Array(arr) => arr.iter().find_map(|item| extract_image(Some(item))),
        _ => None,
    }
}
