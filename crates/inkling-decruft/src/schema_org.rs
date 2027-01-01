use scraper::{Html, Selector};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::LazyLock;

/// Maximum byte size accepted for a single `<script type="application/ld+json">` block (256 KiB).
pub const MAX_JSON_LD_BYTES: usize = 256 * 1024;
/// Maximum number of JSON-LD script blocks processed per document.
pub const MAX_JSON_LD_SCRIPTS: usize = 16;
/// Maximum JSON container nesting depth (`{` / `[`) allowed before parsing.
pub const MAX_JSON_LD_DEPTH: usize = 32;
/// Maximum flattened JSON-LD object nodes collected per document.
pub const MAX_JSON_LD_NODES: usize = 512;

static LD_JSON_SELECTOR: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("script[type='application/ld+json']").expect("valid ld+json selector")
});

/// Scans raw JSON text without allocating and returns `true` if container nesting
/// (`{` or `[` outside string literals) exceeds `max_depth`.
#[must_use]
pub fn exceeds_json_depth(raw: &str, max_depth: usize) -> bool {
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut depth = 0_usize;
    let mut i = 0_usize;

    while i < len {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < len {
                    let b = bytes[i];
                    if b == b'"' {
                        i += 1;
                        break;
                    }
                    if b == b'\\' {
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            }
            b'{' | b'[' => {
                depth += 1;
                if depth > max_depth {
                    return true;
                }
                i += 1;
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
    false
}

fn parse_bounded_json_ld<'a>(mut text_iter: impl Iterator<Item = &'a str>) -> Option<Value> {
    let first = text_iter.next()?;
    if first.len() > MAX_JSON_LD_BYTES {
        return None;
    }
    if let Some(second) = text_iter.next() {
        let initial_len = first.len().checked_add(second.len())?;
        if initial_len > MAX_JSON_LD_BYTES {
            return None;
        }
        let mut raw = String::with_capacity(initial_len);
        raw.push_str(first);
        raw.push_str(second);
        for chunk in text_iter {
            if raw.len().saturating_add(chunk.len()) > MAX_JSON_LD_BYTES {
                return None;
            }
            raw.push_str(chunk);
        }
        let trimmed = raw.trim();
        if exceeds_json_depth(trimmed, MAX_JSON_LD_DEPTH) {
            return None;
        }
        serde_json::from_str::<Value>(trimmed).ok()
    } else {
        let trimmed = first.trim();
        if exceeds_json_depth(trimmed, MAX_JSON_LD_DEPTH) {
            return None;
        }
        serde_json::from_str::<Value>(trimmed).ok()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SchemaOrgMeta {
    pub headline: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub date_published: Option<String>,
    pub image: Option<String>,
    pub isbn: Option<String>,
}

/// Extracts structured metadata from `<script type="application/ld+json">` blocks.
///
/// Unwraps nested `@graph` arrays, prioritizes article/content nodes over site-level
/// `Organization`/`WebSite` nodes, and resolves `@id` references.
#[must_use]
pub fn extract_schema_org(doc: &Html) -> SchemaOrgMeta {
    let mut out = SchemaOrgMeta::default();
    let mut parsed_roots = Vec::new();
    for script in doc.select(&LD_JSON_SELECTOR).take(MAX_JSON_LD_SCRIPTS) {
        if let Some(value) = parse_bounded_json_ld(script.text()) {
            parsed_roots.push(value);
        }
    }

    if parsed_roots.is_empty() {
        return out;
    }

    let mut nodes: Vec<&Map<String, Value>> = Vec::with_capacity(parsed_roots.len());
    for root in &parsed_roots {
        flatten_nodes(root, 0, &mut nodes);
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

fn flatten_nodes<'a>(val: &'a Value, depth: usize, out: &mut Vec<&'a Map<String, Value>>) {
    if depth > MAX_JSON_LD_DEPTH || out.len() >= MAX_JSON_LD_NODES {
        return;
    }
    match val {
        Value::Array(items) => {
            for item in items {
                if out.len() >= MAX_JSON_LD_NODES {
                    break;
                }
                flatten_nodes(item, depth + 1, out);
            }
        }
        Value::Object(map) => {
            if let Some(graph) = map.get("@graph") {
                flatten_nodes(graph, depth + 1, out);
            }
            if out.len() < MAX_JSON_LD_NODES {
                out.push(map);
            }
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

    #[test]
    fn skips_oversized_and_deeply_nested_json_ld_blocks_before_parsing() {
        let deep = format!(
            "{}{}{}",
            "[".repeat(MAX_JSON_LD_DEPTH + 4),
            "1",
            "]".repeat(MAX_JSON_LD_DEPTH + 4)
        );
        assert!(exceeds_json_depth(&deep, MAX_JSON_LD_DEPTH));
        assert!(!exceeds_json_depth(
            r#"{"headline":"[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[["}"#,
            MAX_JSON_LD_DEPTH
        ));

        let padding = "a".repeat(MAX_JSON_LD_BYTES + 64);
        let html = format!(
            r#"<html><head>
            <script type="application/ld+json">{{"headline":"{padding}"}}</script>
            <script type="application/ld+json">{deep}</script>
            <script type="application/ld+json">{{"@type":"Article","headline":"Safe Fallback"}}</script>
            </head><body></body></html>"#
        );
        let doc = Html::parse_document(&html);
        let meta = extract_schema_org(&doc);
        assert_eq!(meta.headline.as_deref(), Some("Safe Fallback"));
    }
}
