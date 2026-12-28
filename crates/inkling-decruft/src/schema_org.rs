use scraper::{Html, Selector};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::LazyLock;

static LD_JSON_SELECTOR: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("script[type='application/ld+json']").expect("valid ld+json selector")
});

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SchemaOrgMeta {
    pub headline: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub date_published: Option<String>,
    pub image: Option<String>,
    pub isbn: Option<String>,
}

/// Extracts structured fields from `<script type="application/ld+json">` blocks,
/// unwrapping nested `@graph` arrays, prioritizing article/content nodes over site-level
/// `Organization`/`WebSite` nodes, and resolving `@id` references.
#[must_use]
pub fn extract_schema_org(doc: &Html) -> SchemaOrgMeta {
    let mut out = SchemaOrgMeta::default();
    let mut parsed_roots = Vec::new();
    for script in doc.select(&LD_JSON_SELECTOR) {
        let mut text_iter = script.text();
        let Some(first) = text_iter.next() else {
            continue;
        };
        let parsed = if let Some(second) = text_iter.next() {
            let mut raw = String::with_capacity(first.len() + second.len());
            raw.push_str(first);
            raw.push_str(second);
            for chunk in text_iter {
                raw.push_str(chunk);
            }
            serde_json::from_str::<Value>(raw.trim())
        } else {
            serde_json::from_str::<Value>(first.trim())
        };
        if let Ok(value) = parsed {
            parsed_roots.push(value);
        }
    }

    if parsed_roots.is_empty() {
        return out;
    }

    let mut nodes: Vec<&Map<String, Value>> = Vec::with_capacity(parsed_roots.len());
    for root in &parsed_roots {
        flatten_nodes(root, &mut nodes);
    }

    let mut by_id: HashMap<&str, &Map<String, Value>> = if nodes.len() > 1 {
        HashMap::with_capacity(nodes.len())
    } else {
        HashMap::new()
    };
    for &node in &nodes {
        if let Some(id) = node.get("@id").and_then(Value::as_str).map(str::trim)
            && !id.is_empty()
        {
            by_id.entry(id).or_insert(node);
        }
    }

    let mut prioritized: Vec<(u8, &Map<String, Value>)> = nodes
        .into_iter()
        .map(|node| (node_priority(node), node))
        .collect();
    prioritized.sort_by_key(|&(priority, _)| priority);

    for (priority, node) in prioritized {
        collect_node(node, priority, &by_id, &mut out);
        if out.headline.is_some()
            && out.description.is_some()
            && out.author.is_some()
            && out.date_published.is_some()
            && out.image.is_some()
            && out.isbn.is_some()
        {
            break;
        }
    }
    out
}

fn flatten_nodes<'a>(val: &'a Value, out: &mut Vec<&'a Map<String, Value>>) {
    match val {
        Value::Array(items) => {
            for item in items {
                flatten_nodes(item, out);
            }
        }
        Value::Object(map) => {
            if let Some(graph) = map.get("@graph") {
                flatten_nodes(graph, out);
            }
            out.push(map);
        }
        _ => {}
    }
}

fn node_priority(map: &Map<String, Value>) -> u8 {
    let mut best = 2_u8;
    if let Some(ty) = map.get("@type") {
        let check = |raw: &str| -> u8 {
            let short = raw.rsplit('/').next().unwrap_or(raw);
            match short {
                "Article" | "NewsArticle" | "BlogPosting" | "TechArticle" | "ScholarlyArticle"
                | "Report" | "Posting" | "SocialMediaPosting" | "Book" | "Review" => 0,
                "WebPage" | "ItemPage" | "ProfilePage" => 1,
                "Organization" | "WebSite" | "BreadcrumbList" | "Person" | "ImageObject"
                | "SearchAction" => 3,
                _ => 2,
            }
        };
        match ty {
            Value::String(s) => best = best.min(check(s)),
            Value::Array(arr) => {
                for entry in arr {
                    if let Some(s) = entry.as_str() {
                        best = best.min(check(s));
                    }
                }
            }
            _ => {}
        }
    }
    best
}

fn collect_node(
    map: &Map<String, Value>,
    priority: u8,
    by_id: &HashMap<&str, &Map<String, Value>>,
    out: &mut SchemaOrgMeta,
) {
    if out.headline.is_none() {
        out.headline = str_field(map.get("headline")).or_else(|| {
            if priority <= 2 {
                str_field(map.get("name"))
            } else {
                None
            }
        });
    }
    if out.description.is_none() && priority <= 2 {
        out.description = str_field(map.get("description"));
    }
    if out.date_published.is_none() {
        out.date_published = str_field(map.get("datePublished"));
    }
    if out.isbn.is_none() {
        out.isbn = str_field(map.get("isbn"));
    }
    if out.author.is_none() {
        out.author = extract_author(map.get("author"), by_id, 0);
    }
    if out.image.is_none() && priority <= 2 {
        out.image = extract_image(map.get("image"), by_id, 0);
    }
}

#[must_use]
fn str_slice(val: Option<&Value>) -> Option<&str> {
    let s = val?.as_str()?.trim();
    (!s.is_empty()).then_some(s)
}

fn str_field(val: Option<&Value>) -> Option<String> {
    str_slice(val).map(str::to_owned)
}

fn extract_author(
    val: Option<&Value>,
    by_id: &HashMap<&str, &Map<String, Value>>,
    depth: u8,
) -> Option<String> {
    if depth > 3 {
        return None;
    }
    match val? {
        Value::String(s) => (!s.trim().is_empty()).then(|| s.trim().to_owned()),
        Value::Object(map) => {
            if let Some(name) = str_field(map.get("name")) {
                return Some(name);
            }
            if let Some(id) = str_slice(map.get("@id"))
                && let Some(target) = by_id.get(id)
            {
                return str_field(target.get("name"));
            }
            None
        }
        Value::Array(arr) => arr
            .iter()
            .find_map(|item| extract_author(Some(item), by_id, depth + 1)),
        _ => None,
    }
}

fn extract_image(
    val: Option<&Value>,
    by_id: &HashMap<&str, &Map<String, Value>>,
    depth: u8,
) -> Option<String> {
    if depth > 3 {
        return None;
    }
    match val? {
        Value::String(s) => (!s.trim().is_empty()).then(|| s.trim().to_owned()),
        Value::Object(map) => {
            if let Some(url) =
                str_field(map.get("url")).or_else(|| str_field(map.get("contentUrl")))
            {
                return Some(url);
            }
            if let Some(id) = str_slice(map.get("@id"))
                && let Some(target) = by_id.get(id)
            {
                return str_field(target.get("url"))
                    .or_else(|| str_field(target.get("contentUrl")));
            }
            None
        }
        Value::Array(arr) => arr
            .iter()
            .find_map(|item| extract_image(Some(item), by_id, depth + 1)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwraps_json_ld_graph_arrays_prioritizing_article_and_resolving_id_refs() {
        let html = r#"
        <html><head>
        <script type="application/ld+json">
        {
          "@context": "https://schema.org",
          "@graph": [
            {
              "@type": "Organization",
              "@id": "https://acme.test/#org",
              "name": "Acme Publishing",
              "description": "Generic publisher blurb"
            },
            {
              "@type": "WebSite",
              "@id": "https://acme.test/#website",
              "name": "Acme Tech Blog",
              "description": "Site tagline"
            },
            {
              "@type": "Person",
              "@id": "https://acme.test/#author-ada",
              "name": "Ada Lovelace"
            },
            {
              "@type": "ImageObject",
              "@id": "https://acme.test/#primaryimage",
              "contentUrl": "https://acme.test/images/hero.jpg"
            },
            {
              "@type": ["Article", "TechArticle"],
              "headline": "Deep Dive Into Rust Parsers",
              "description": "How to build fast zero-copy parsers.",
              "datePublished": "2026-03-14",
              "author": { "@id": "https://acme.test/#author-ada" },
              "image": { "@id": "https://acme.test/#primaryimage" }
            }
          ]
        }
        </script>
        </head><body></body></html>
        "#;

        let doc = Html::parse_document(html);
        let meta = extract_schema_org(&doc);
        assert_eq!(
            meta.headline.as_deref(),
            Some("Deep Dive Into Rust Parsers")
        );
        assert_eq!(
            meta.description.as_deref(),
            Some("How to build fast zero-copy parsers.")
        );
        assert_eq!(meta.author.as_deref(), Some("Ada Lovelace"));
        assert_eq!(meta.date_published.as_deref(), Some("2026-03-14"));
        assert_eq!(
            meta.image.as_deref(),
            Some("https://acme.test/images/hero.jpg")
        );
    }

    #[test]
    fn returns_default_meta_immediately_when_no_ld_json_scripts_exist() {
        let doc = Html::parse_document(
            r#"<html><head><script type="text/javascript">var x = 1;</script></head><body><p>Hello</p></body></html>"#,
        );
        assert_eq!(extract_schema_org(&doc), SchemaOrgMeta::default());
    }
}
