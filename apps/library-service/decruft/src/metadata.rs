use std::collections::HashSet;
use std::sync::LazyLock;

use ego_tree::NodeId;
use regex::Regex;
use scraper::{ElementRef, Html};
use serde_json::Value;
use url::Url;

use crate::dom;
use crate::types::Metadata;

const MAX_AUTHORS: usize = 10;

/// What the page says about itself in its meta tags, its schema.org data and,
/// failing those, its markup.
#[must_use]
pub fn extract_metadata(html: &Html, url: Option<&str>, schema: Option<&Value>) -> Metadata {
    let page = Page {
        html,
        tags: meta_tags(html),
        schema,
        url: url.and_then(|url| Url::parse(url).ok()),
    };
    let site = page.site_name();
    Metadata {
        title: page
            .best_title(&site)
            .map(|title| clean_title(&title, &site)),
        description: page.description(),
        image: page.image(),
        published: page.published(),
        author: page.author(),
    }
}

struct Page<'a> {
    html: &'a Html,
    tags: Vec<MetaTag>,
    schema: Option<&'a Value>,
    url: Option<Url>,
}

struct MetaTag {
    name: String,
    property: String,
    content: String,
}

fn meta_tags(html: &Html) -> Vec<MetaTag> {
    let tags = dom::select_ids(html, "meta").into_iter();
    tags.filter_map(|tag| {
        let content = dom::get_attr(html, tag, "content").filter(|content| !content.is_empty())?;
        let named = |attr| dom::get_attr(html, tag, attr).unwrap_or_default();
        Some(MetaTag {
            name: named("name").to_lowercase(),
            property: named("property").to_lowercase(),
            // Some pages escape what they already escaped.
            content: dom::decode_entities(&content).trim().to_string(),
        })
    })
    .collect()
}

/// A template left unfilled, such as `#author.fullName}`, or a value of
/// nothing but punctuation. A leading hashtag alone is real text.
fn is_placeholder(value: &str) -> bool {
    static UNFILLED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"[{}]|^#[a-zA-Z_$][\w$]*(?:\.[\w$]+)+$").expect("a valid pattern")
    });
    UNFILLED.is_match(value) || !value.chars().any(char::is_alphanumeric)
}

fn usable(value: String) -> Option<String> {
    (!is_placeholder(&value)).then_some(value)
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn unique<T: Eq + std::hash::Hash + Clone>(values: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut seen = HashSet::new();
    values
        .into_iter()
        .filter(|value| seen.insert(value.clone()))
        .collect()
}

impl Page<'_> {
    fn named(&self, name: &str) -> Option<String> {
        let found = self.tags.iter().find(|tag| tag.name == name);
        found.map(|tag| tag.content.clone())
    }

    fn property(&self, property: &str) -> Option<String> {
        let found = self.tags.iter().find(|tag| tag.property == property);
        found.map(|tag| tag.content.clone())
    }

    fn first(&self, selector: &str) -> Option<NodeId> {
        dom::select_ids(self.html, selector).into_iter().next()
    }

    fn text(&self, node: NodeId) -> String {
        dom::text_content(self.html, node).trim().to_string()
    }

    /// The text a reader sees, without scripts and styles.
    fn visible_text(&self, node: NodeId) -> String {
        let Some(element) = self.html.tree.get(node).and_then(ElementRef::wrap) else {
            return String::new();
        };
        let mut text = String::new();
        for node in element.descendants() {
            let Some(own) = node.value().as_text() else {
                continue;
            };
            let is_hidden = node.ancestors().any(|above| {
                let name = above.value().as_element().map(scraper::node::Element::name);
                matches!(name, Some("script" | "style" | "noscript"))
            });
            if !is_hidden {
                text.push_str(own);
            }
        }
        collapse(&text)
    }

    /// A property of the schema.org data by its dotted path: at the top of an
    /// item, or else anywhere inside of one. Several values are joined.
    fn schema(&self, path: &str) -> Option<String> {
        let data = self.schema?;
        let path: Vec<&str> = path.split('.').collect();
        let mut found = schema_values(data, &path, true);
        if found.is_empty() {
            found = schema_values(data, &path, false);
        }
        found.retain(|value| !value.is_empty());
        (!found.is_empty()).then(|| unique(found).join(", "))
    }

    fn site_name(&self) -> String {
        let name = self
            .schema("publisher.name")
            .and_then(usable)
            .or_else(|| self.property("og:site_name").and_then(usable))
            .or_else(|| self.named("og:site_name").and_then(usable))
            .or_else(|| self.schema("WebSite.name").and_then(usable))
            .or_else(|| self.schema("sourceOrganization.name").and_then(usable))
            .or_else(|| self.named("copyright").and_then(usable))
            .or_else(|| self.schema("copyrightHolder.name").and_then(usable))
            .or_else(|| self.schema("isPartOf.name").and_then(usable))
            .or_else(|| self.named("application-name").and_then(usable));
        // Some pages give their whole title as the name of the site.
        name.filter(|name| dom::count_words(name) <= 6)
            .unwrap_or_default()
    }

    /// The first title that is more than the name of the site or the writer.
    fn best_title(&self, site: &str) -> Option<String> {
        let text_of = |selector| self.first(selector).map(|node| self.text(node));
        let candidates = [
            self.property("og:title"),
            self.named("twitter:title"),
            self.schema("headline"),
            self.named("title"),
            self.named("sailthru.title"),
            text_of("title"),
            text_of("h1"),
        ];
        let candidates: Vec<_> = candidates
            .into_iter()
            .flatten()
            .filter_map(usable)
            .collect();
        let author = self.property("author").filter(|author| !author.is_empty());
        let author = author.or_else(|| self.named("author")).unwrap_or_default();
        let author = author.to_lowercase();
        let site = site.trim().to_lowercase();
        let bare = |text: &str| text.replace(|c: char| !c.is_ascii_alphanumeric(), "");
        let host = self.url.as_ref().and_then(Url::host_str).unwrap_or("");
        let host = host.strip_prefix("www.").unwrap_or(host);
        let domain = bare(host.rsplit_once('.').map_or(host, |(name, _)| name));
        let is_identifier = |title: &str| {
            let title = title.trim().to_lowercase();
            title == author || title == site || (!domain.is_empty() && bare(&title) == domain)
        };
        let best = candidates.iter().find(|title| !is_identifier(title));
        best.or(candidates.first()).cloned()
    }

    fn description(&self) -> Option<String> {
        self.named("description")
            .and_then(usable)
            .or_else(|| self.property("description").and_then(usable))
            .or_else(|| self.property("og:description").and_then(usable))
            .or_else(|| self.schema("description").and_then(usable))
            .or_else(|| self.named("twitter:description").and_then(usable))
            .or_else(|| self.named("sailthru.description").and_then(usable))
    }

    fn image(&self) -> Option<String> {
        let given = |value: &String| !value.is_empty();
        self.property("og:image")
            .filter(given)
            .or_else(|| self.named("twitter:image").filter(given))
            .or_else(|| self.schema("image.url"))
            .or_else(|| self.named("sailthru.image.full").filter(given))
    }

    fn author(&self) -> Option<String> {
        let marked = self
            .named("sailthru.author")
            .and_then(usable)
            .or_else(|| self.property("article:author").and_then(usable))
            .or_else(|| self.property("author").and_then(usable))
            .or_else(|| self.named("author").and_then(usable))
            .or_else(|| self.named("byl").and_then(usable))
            .or_else(|| self.named("authorlist").and_then(usable));
        marked
            .map(|author| clean_author(&author))
            .filter(|author| !author.is_empty())
            .or_else(|| self.paper_authors())
            .or_else(|| self.schema_authors())
            .or_else(|| self.linked_authors())
            .or_else(|| self.marked_authors())
            .or_else(|| self.author_near_heading())
    }

    /// Research papers list one writer per tag, last name first.
    fn paper_authors(&self) -> Option<String> {
        let named = |is_author: fn(&MetaTag) -> bool| {
            let tags = self.tags.iter().filter(|tag| is_author(tag));
            let names = tags.filter(|tag| !is_placeholder(&tag.content));
            let names = names.map(|tag| match tag.content.rsplit_once(", ") {
                Some((last, first)) => format!("{first} {last}"),
                None => tag.content.clone(),
            });
            names.collect::<Vec<_>>()
        };
        let mut names = named(|tag| tag.name == "citation_author");
        if names.is_empty() {
            names = named(|tag| tag.property == "dc.creator");
        }
        (!names.is_empty()).then(|| names.join(", "))
    }

    fn schema_authors(&self) -> Option<String> {
        let names = self.schema("author.name")?;
        let names = names.split(',').map(str::trim);
        listed(names.filter(|name| !is_placeholder(name)))
    }

    /// Goes before the `.author` elements, one of which often wraps a biography.
    fn linked_authors(&self) -> Option<String> {
        let links = dom::select_ids(self.html, r#"a[rel~="author"], address[rel~="author"]"#);
        if links.len() > 3 {
            return None;
        }
        let names: Vec<_> = links.iter().map(|link| self.visible_text(*link)).collect();
        let names = names.iter().map(String::as_str);
        listed(names.filter(|name| name.chars().count() < 100 && is_name(name)))
    }

    fn marked_authors(&self) -> Option<String> {
        // More than a few of a loose match are comments, quotes or a list of
        // contributors.
        let selectors = [
            (r#"[itemprop="author"]"#, usize::MAX),
            (".author", 3),
            (r#"[href*="/author/"]"#, 3),
            (".authors a", 3),
        ];
        let mut names = Vec::new();
        for (selector, most) in selectors {
            let matches = dom::select_ids(self.html, selector);
            if matches.len() > most {
                continue;
            }
            for node in matches {
                let name = self.author_name(node);
                let parts = name.split(',').map(str::trim);
                names.extend(parts.filter(|name| is_name(name)).map(str::to_string));
            }
        }
        let names = unique(names);
        let holds_another = |name: &String| {
            let mut others = names.iter().filter(|other| *other != name);
            others.any(|other| name.contains(other.as_str()))
        };
        let names = names.iter().filter(|name| !holds_another(name));
        listed(names.map(String::as_str))
    }

    /// A writer's card often wraps a name, a role and a picture in one element,
    /// so a short part of it beats the whole.
    fn author_name(&self, node: NodeId) -> String {
        let text = self.visible_text(node);
        for part in dom::select_within(self.html, node, "span, a, p") {
            let part = self.visible_text(part);
            if (2..=50).contains(&part.chars().count()) && part != text {
                return part;
            }
        }
        if text.chars().count() <= 100 {
            text
        } else {
            String::new()
        }
    }

    fn author_near_heading(&self) -> Option<String> {
        let heading = self.first("h1")?;
        let mut sibling = dom::next_element(self.html, heading);
        for _ in 0..3 {
            let Some(node) = sibling else { break };
            if let Some(name) = self.author_beside_date(node) {
                return Some(name);
            }
            sibling = dom::next_element(self.html, node);
        }
        let mut scope = Some(heading);
        for _ in 0..3 {
            let around = scope?;
            for step in [dom::previous_element, dom::next_element] {
                let near =
                    std::iter::successors(step(self.html, around), |node| step(self.html, *node));
                if let Some(name) = near.take(3).find_map(|node| self.byline(node)) {
                    return Some(name);
                }
            }
            scope = dom::parent_element(self.html, around);
        }
        None
    }

    /// The name next to the date in a line of details under the heading.
    fn author_beside_date(&self, node: NodeId) -> Option<String> {
        let parts = dom::select_within(self.html, node, "p, time");
        let is_date_inside = parts
            .iter()
            .any(|part| date_in(&self.text(*part)).is_some());
        let text = self.text(node);
        if !is_date_inside && date_in(&text).is_none() {
            return None;
        }
        let name_of = |node, most| {
            let name = self.text(node).replace('\u{a0}', " ");
            let is_short = !name.is_empty() && name.chars().count() < most;
            (is_short && date_in(&name).is_none()).then_some(name)
        };
        // Several links are categories or tags.
        if let [link] = dom::select_within(self.html, node, "a")[..]
            && let Some(name) = name_of(link, 100)
        {
            return Some(name);
        }
        if !is_date_inside || text.chars().count() >= 300 {
            return None;
        }
        let mut paragraphs = parts
            .into_iter()
            .filter(|part| dom::is_tag(self.html, *part, "p"));
        paragraphs.find_map(|part| name_of(part, 150))
    }

    fn byline(&self, node: NodeId) -> Option<String> {
        static BY: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)^By\s+([A-Z].+)$").expect("a valid pattern"));
        let parts = dom::select_within(self.html, node, "p, span, address");
        std::iter::once(node).chain(parts).find_map(|part| {
            let text = self.text(part).replace('\u{a0}', " ");
            let is_short = text.chars().count() < 50;
            let found = is_short.then(|| BY.captures(&text)).flatten()?;
            Some(found[1].trim().to_string())
        })
    }

    fn published(&self) -> Option<String> {
        self.schema("datePublished")
            .and_then(usable)
            .or_else(|| self.named("publishdate").and_then(usable))
            .or_else(|| self.property("article:published_time").and_then(usable))
            .or_else(|| {
                let marked = self.first(r#"abbr[itemprop="datePublished"]"#)?;
                let date = dom::get_attr(self.html, marked, "title")?;
                usable(date.trim().to_string())
            })
            .or_else(|| self.time_element().and_then(usable))
            .or_else(|| self.named("sailthru.date").and_then(usable))
            .or_else(|| self.date_near_heading())
    }

    fn time_element(&self) -> Option<String> {
        let times = dom::select_ids(self.html, "time").into_iter();
        let mut own = times.filter(|time| !self.is_linked_to_other_page(*time));
        own.find_map(|time| {
            let given = dom::get_attr(self.html, time, "datetime").unwrap_or_default();
            let given = given.trim();
            let date = if given.is_empty() {
                self.text(time)
            } else {
                given.to_string()
            };
            (!date.is_empty()).then_some(date)
        })
    }

    /// A card for a related article holds that article's date inside a link to
    /// it. A date that links to this page, or out to another site, is this
    /// page's own.
    fn is_linked_to_other_page(&self, node: NodeId) -> bool {
        let linked =
            std::iter::successors(Some(node), |node| dom::parent_element(self.html, *node))
                .filter(|node| dom::is_tag(self.html, *node, "a"))
                .find_map(|link| dom::get_attr(self.html, link, "href"));
        let (Some(href), Some(own)) = (linked, &self.url) else {
            return false;
        };
        let href = href.trim();
        if href.is_empty() || href.starts_with('#') {
            return false;
        }
        own.join(href).is_ok_and(|target| {
            target.origin() == own.origin()
                && target.path().trim_end_matches('/') != own.path().trim_end_matches('/')
        })
    }

    fn date_near_heading(&self) -> Option<String> {
        let heading = self.first("h1")?;
        let near = |step: fn(&Html, NodeId) -> Option<NodeId>| {
            std::iter::successors(step(self.html, heading), move |node| step(self.html, *node))
                .take(3)
        };
        let marked = |node| {
            let parts = dom::select_within(self.html, node, "p, time");
            parts.into_iter().find_map(|part| date_in(&self.text(part)))
        };
        // Loose text above a heading is navigation as often as a date.
        near(dom::next_element)
            .find_map(|node| marked(node).or_else(|| date_in(&self.text(node))))
            .or_else(|| near(dom::previous_element).find_map(marked))
    }
}

fn is_name(name: &str) -> bool {
    let is_label = ["author", "authors"]
        .iter()
        .any(|label| name.eq_ignore_ascii_case(label));
    !is_label && !is_placeholder(name)
}

fn listed<'a>(names: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut names = unique(names);
    names.truncate(MAX_AUTHORS);
    (!names.is_empty()).then(|| names.join(", "))
}

fn clean_author(author: &str) -> String {
    static STEPS: LazyLock<[(Regex, &str); 4]> = LazyLock::new(|| {
        [
            (r"(?i)^by\s+", ""),
            (r"(?i)\(?\s*https?://\S+\s*\)?", ""),
            (r"(?i),?\s+and\s+", ", "),
            (r"\s*[-–—|]\s*$", ""),
        ]
        .map(|(pattern, with)| (Regex::new(pattern).expect("a valid pattern"), with))
    });
    let mut author = author.to_string();
    for (pattern, with) in STEPS.iter() {
        author = pattern.replace_all(&author, *with).into_owned();
    }
    author.trim().to_string()
}

fn schema_values(data: &Value, path: &[&str], is_exact: bool) -> Vec<String> {
    match data {
        Value::String(text) if path.is_empty() => vec![text.clone()],
        Value::Array(items) => {
            let values = items.iter();
            values
                .flat_map(|item| match item {
                    Value::Number(number) if path.is_empty() => vec![number.to_string()],
                    _ => schema_values(item, path, is_exact),
                })
                .collect()
        }
        Value::Object(fields) => {
            let Some((name, rest)) = path.split_first() else {
                let name = fields.get("name").and_then(Value::as_str);
                return name.map(str::to_string).into_iter().collect();
            };
            if let Some(value) = fields.get(*name) {
                return schema_values(value, rest, true);
            }
            if is_exact {
                return Vec::new();
            }
            let inner = fields.values();
            inner
                .flat_map(|value| schema_values(value, path, false))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// A date written out in English, as `26 February 2025` or `February 26, 2025`.
fn date_in(text: &str) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    static DATES: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        let month = format!("(?<month>{})", MONTHS.join("|"));
        [
            format!(r"(?i)\b(?<day>\d{{1,2}})\s+{month}\s+(?<year>\d{{4}})\b"),
            format!(r"(?i)\b{month}\s+(?<day>\d{{1,2}}),?\s+(?<year>\d{{4}})\b"),
        ]
        .map(|pattern| Regex::new(&pattern).expect("a valid pattern"))
    });
    let date = DATES.iter().find_map(|pattern| pattern.captures(text))?;
    let month = date["month"].to_lowercase();
    let month = MONTHS.iter().position(|name| *name == month)? + 1;
    let (year, day) = (&date["year"], &date["day"]);
    Some(format!("{year}-{month:02}-{day:0>2}T00:00:00+00:00"))
}

/// Takes the name of the site off a title, by the name when it is known and by
/// its shape otherwise.
fn clean_title(title: &str, site: &str) -> String {
    let without_site = || without_site_name(title, site);
    let is_known = !site.is_empty() && site.to_lowercase() != title.to_lowercase();
    let cleaned = is_known.then(without_site).flatten();
    let cleaned = cleaned.or_else(|| without_short_end(title));
    cleaned.unwrap_or(title).trim().to_string()
}

fn without_site_name<'a>(title: &'a str, site: &str) -> Option<&'a str> {
    static SEPARATOR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\s+[|\-–—/·]\s+").expect("a valid pattern"));
    let name = regex::escape(site);
    let ends = [
        format!(r"(?i)\s*[|\-–—/·]\s*{name}\s*$"),
        format!(r"(?i)^\s*{name}\s*[|\-–—/·]\s*"),
    ];
    for end in ends {
        let found = Regex::new(&end).ok().and_then(|end| end.find(title));
        if let Some(found) = found {
            let is_prefix = found.start() == 0;
            return Some(if is_prefix {
                &title[found.end()..]
            } else {
                &title[..found.start()]
            });
        }
    }

    // The title may shorten the name: "CORS - HTTP | MDN" is on "MDN Web Docs".
    // Short sections between the title and the name go with it.
    let separators: Vec<_> = SEPARATOR.find_iter(title).collect();
    let (first, last) = (separators.first()?, separators.last()?);
    let is_site = |part: &str| {
        let part = part.trim().to_lowercase();
        !part.is_empty() && site.to_lowercase().contains(&part)
    };
    let is_section = |part: &str| dom::count_words(part) <= 3;
    if is_site(&title[last.end()..]) {
        let mut cut = last.start();
        for separator in separators.iter().rev().skip(1) {
            if !is_section(&title[separator.end()..cut]) {
                break;
            }
            cut = separator.start();
        }
        return Some(&title[..cut]);
    }
    if is_site(&title[..first.start()]) {
        let mut cut = first.end();
        for separator in &separators[1..] {
            if !is_section(&title[cut..separator.start()]) {
                break;
            }
            cut = separator.end();
        }
        return Some(&title[cut..]);
    }
    None
}

/// A short part at the end of a title, or before a strong separator at its
/// start, is most likely the name of the site.
fn without_short_end(title: &str) -> Option<&str> {
    static STRONG: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\s+[|/·]\s+").expect("a valid pattern"));
    static DASH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\s+[-–—]\s+").expect("a valid pattern"));
    let words = |text: &str| dom::count_words(text);
    let strong: Vec<_> = STRONG.find_iter(title).collect();
    let is_site = |title: &str, site: &str| {
        words(site) <= 3 && words(title) >= 2 && words(title) >= words(site) * 2
    };
    if let (Some(first), Some(last)) = (strong.first(), strong.last()) {
        if is_site(&title[..last.start()], &title[last.end()..]) {
            return Some(&title[..last.start()]);
        }
        if is_site(&title[first.end()..], &title[..first.start()]) {
            return Some(&title[first.end()..]);
        }
    }
    // Titles use dashes of their own, so less is taken off at one.
    let dash = DASH.find_iter(title).last()?;
    let (kept, site) = (&title[..dash.start()], &title[dash.end()..]);
    (words(site) <= 2 && words(kept) >= 2 && words(kept) > words(site)).then_some(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(html: &str) -> Metadata {
        let url = Some("https://www.example.com/posts/one");
        extract_metadata(&Html::parse_document(html), url, None)
    }

    fn with_schema(schema: &Value) -> Metadata {
        extract_metadata(&Html::parse_document(""), None, Some(schema))
    }

    #[test]
    fn a_title_loses_the_name_of_the_site() {
        for (title, site, expected) in [
            ("A long read | The Site", "The Site", "A long read"),
            (
                "The Site: news — A long read",
                "The Site",
                "The Site: news — A long read",
            ),
            ("The Site - A long read", "The Site", "A long read"),
            ("CORS - HTTP | MDN", "MDN Web Docs", "CORS"),
            (
                "Outside the web, by hand · V8",
                "",
                "Outside the web, by hand",
            ),
            (
                "Friday Facts #282 - 0.17 in sight",
                "",
                "Friday Facts #282 - 0.17 in sight",
            ),
            (
                "Issue 85 – Firefox Nightly News",
                "",
                "Issue 85 – Firefox Nightly News",
            ),
            ("Rust", "Rust", "Rust"),
        ] {
            assert_eq!(clean_title(title, site), expected, "{title}");
        }
    }

    #[test]
    fn a_title_is_not_the_name_of_the_site_or_writer() {
        let page = r#"<meta property="og:title" content="Example"><title>Ann Lee</title>
            <meta name="author" content="Ann Lee"><h1>How ink dries</h1>"#;
        assert_eq!(read(page).title.as_deref(), Some("How ink dries"));
    }

    #[test]
    fn placeholders_are_passed_over() {
        let page = r##"<meta name="description" content="{{description}}">
            <meta property="og:description" content="About ink.">
            <meta name="author" content="#author.fullName"><a rel="author">Ann Lee</a>"##;
        let page = read(page);
        assert_eq!(page.description.as_deref(), Some("About ink."));
        assert_eq!(page.author.as_deref(), Some("Ann Lee"));
    }

    #[test]
    fn writers_are_read_from_wherever_a_page_names_them() {
        for (page, expected) in [
            (
                r#"<meta name="author" content="By Ann Lee and Bo Chen">"#,
                "Ann Lee, Bo Chen",
            ),
            (
                r#"<meta name="citation_author" content="Lee, Ann"><meta name="citation_author" content="Bo Chen">"#,
                "Ann Lee, Bo Chen",
            ),
            (
                r#"<div class="author"><style>a{}</style><span>Ann Lee</span> Senior writer</div>"#,
                "Ann Lee",
            ),
            ("<h1>Ink</h1><p>By Ann Lee</p>", "Ann Lee"),
            (
                "<h1>Ink</h1><div><p>Ann Lee</p><p>May 4, 2024</p></div>",
                "Ann Lee",
            ),
        ] {
            assert_eq!(read(page).author.as_deref(), Some(expected), "{page}");
        }
    }

    #[test]
    fn schema_values_are_found_in_lists_and_inside_of_others() {
        let schema = json!([
            { "@type": "WebPage" },
            { "@type": "Article", "author": [{ "name": "Ann Lee" }, { "name": "Bo Chen" }],
              "image": { "url": "https://example.com/a.png" } },
        ]);
        let page = with_schema(&schema);
        assert_eq!(page.author.as_deref(), Some("Ann Lee, Bo Chen"));
        assert_eq!(page.image.as_deref(), Some("https://example.com/a.png"));
        let nested = json!({ "mainEntity": { "datePublished": "2024-05-04" } });
        assert_eq!(
            with_schema(&nested).published.as_deref(),
            Some("2024-05-04")
        );
    }

    #[test]
    fn a_date_belongs_to_the_page_and_not_to_a_card_on_it() {
        let page = r#"<a href="/posts/two"><time datetime="2020-01-01">then</time></a>
            <a href="/posts/one/"><time datetime="2024-05-04">now</time></a>"#;
        assert_eq!(read(page).published.as_deref(), Some("2024-05-04"));
        let written = "<div><p>1 March 2024</p></div><h1>Ink</h1><p>Nothing here.</p>";
        let expected = Some("2024-03-01T00:00:00+00:00");
        assert_eq!(read(written).published.as_deref(), expected);
        let navigation = "<div>Blog, March 1, 2026</div><h1>Ink</h1>";
        assert_eq!(read(navigation).published, None);
    }
}
