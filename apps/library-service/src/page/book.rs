//! Pages about a book: `packages/ingestion/src/book.ts`.

use super::json_ld::{blocks, type_names};
use super::markup::Markup;
use super::video::{asked, segments};
use super::{address, unique, words};
use crate::epub::isbn;
use percent_encoding::percent_decode_str;
use regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;
use url::Url;

/// What the address alone says of the book it leads to.
#[derive(Default)]
pub struct Link {
    pub isbn: Option<String>,
    pub title: Option<String>,
}

/// Amazon's pages count only when the product is named by an ISBN-10, as print books are.
pub fn link(url: &str) -> Option<Link> {
    static AMAZON: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:www\.|smile\.)?amazon\.(?:com|ca|com\.au|com\.br|com\.mx|co\.uk|co\.jp|de|fr|it|es|nl|se|pl|in|sg|ae|sa|com\.tr|com\.be)$")
            .expect("a valid pattern")
    });
    let url = Url::parse(url).ok()?;
    let host = url
        .host_str()
        .filter(|_| matches!(url.scheme(), "http" | "https"))?;
    let path = segments(&url);
    let at = |name: &str| path.iter().position(|segment| *segment == name);
    let a_book = Some(Link::default());
    let with_isbn = |isbn: String| {
        Some(Link {
            isbn: Some(isbn),
            title: None,
        })
    };
    match host {
        "goodreads.com" | "www.goodreads.com" => {
            let show = at("show").filter(|show| *show > 0 && path[show - 1] == "book")?;
            path.get(show + 1).and(a_book)
        }
        "openlibrary.org" | "www.openlibrary.org" => match path[..] {
            ["isbn", held, ..] => with_isbn(isbn(held)?),
            ["works" | "books", _, ..] => a_book,
            _ => None,
        },
        "app.thestorygraph.com" => matches!(path[..], ["books", _, ..]).then(Link::default),
        "bookshop.org" | "uk.bookshop.org" | "www.bookshop.org" => {
            let held = asked(&url, "ean").and_then(|held| isbn(&held));
            let held = held.or_else(|| isbn(path.last()?));
            match path[..] {
                ["p", "books", ..] | ["books" | "book", ..] => held.map_or(a_book, with_isbn),
                ["a", ..] => with_isbn(held?),
                _ => None,
            }
        }
        _ if AMAZON.is_match(host) => {
            let product = at("product").filter(|at| *at > 0 && path[at - 1] == "gp");
            let named = at("dp").or(product)?;
            let number = path.get(named + 1).filter(|number| number.len() == 10)?;
            let slug = at("dp").and_then(|dp| path.get(dp.checked_sub(1)?));
            Some(Link {
                isbn: Some(isbn(number)?),
                title: slug.and_then(|slug| slug_title(slug)),
            })
        }
        _ => None,
    }
}

fn slug_title(slug: &str) -> Option<String> {
    let title = percent_decode_str(slug).decode_utf8();
    let title = title.map_or_else(|_| slug.to_string(), |title| title.into_owned());
    let title = words(&title.replace(['-', '_'], " "));
    (!title.is_empty()).then_some(title)
}

fn number_of_pages(value: &Value) -> Option<u64> {
    let count = match value {
        Value::Number(count) => count.as_f64()?,
        Value::String(count) => leading_number(count)? as f64,
        _ => return None,
    };
    (1.0..=20_000.0)
        .contains(&count)
        .then(|| count.round() as u64)
}

/// `Number.parseInt` for a number that has no sign.
pub fn leading_number(text: &str) -> Option<u64> {
    let text = crate::text::trim(text);
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    text[..end].parse().ok()
}

fn isbn_of(value: &Value) -> Option<String> {
    match value {
        Value::String(value) => isbn(value),
        Value::Number(value) => isbn(&value.to_string()),
        _ => None,
    }
}

fn names(value: &Value) -> Vec<String> {
    match value {
        Value::String(name) => vec![words(name)],
        Value::Array(values) => values.iter().flat_map(names).collect(),
        Value::Object(person) => {
            let name = person.get("name").and_then(Value::as_str);
            vec![words(name.unwrap_or_default())]
        }
        _ => Vec::new(),
    }
}

fn pictures(value: &Value, page_url: &str) -> Vec<String> {
    match value {
        Value::String(url) => address(url, page_url).into_iter().collect(),
        Value::Array(values) => {
            let all = values.iter().flat_map(|value| pictures(value, page_url));
            all.collect()
        }
        Value::Object(_) if !value["url"].is_null() => pictures(&value["url"], page_url),
        Value::Object(_) => pictures(&value["contentUrl"], page_url),
        _ => Vec::new(),
    }
}

/// The block of the page that describes a book.
fn described(value: &Value, depth: usize) -> Option<&Value> {
    if depth > 20 {
        return None;
    }
    match value {
        Value::Array(values) => values.iter().find_map(|value| described(value, depth + 1)),
        Value::Object(_) if type_names(&value["@type"]).any(|name| name == "Book") => Some(value),
        Value::Object(_) => ["@graph", "mainEntity", "mainEntityOfPage"]
            .iter()
            .find_map(|name| described(&value[*name], depth + 1)),
        _ => None,
    }
}

pub struct PageBook {
    pub book: Value,
    pub title: Option<String>,
    pub author: Option<String>,
}

/// The first that the page gives a value, by `property` before `name`.
fn meta(page: &Markup, names: &[&str]) -> String {
    let named = names.iter().map(|name| {
        let by = |kind: &str| page.first(&format!(r#"meta[{kind}="{name}"]"#));
        let node = by("property").or_else(|| by("name"));
        let content = node.and_then(|node| page.attribute(node, "content"));
        words(content.unwrap_or_default())
    });
    named
        .into_iter()
        .find(|name| !name.is_empty())
        .unwrap_or_default()
}

/// The book a page describes, or `None` when it says that it is something else and its address is
/// no known book page.
pub fn from_page(page: &Markup, page_url: &str, link: Option<&Link>) -> Option<PageBook> {
    let blocks = blocks(page);
    let about = blocks.iter().find_map(|block| described(block, 0));
    let kind = meta(page, &["og:type"]).to_lowercase();
    if about.is_none() && link.is_none() && kind != "books.book" && kind != "book" {
        return None;
    }
    let about = about.unwrap_or(&Value::Null);
    let editions = match &about["workExample"] {
        Value::Array(editions) => editions.iter().collect(),
        edition => vec![edition],
    };
    let number = isbn_of(&about["isbn"])
        .or_else(|| {
            editions
                .iter()
                .find_map(|edition| isbn_of(&edition["isbn"]))
        })
        .or_else(|| isbn(&meta(page, &["books:isbn", "book:isbn"])))
        .or_else(|| link.and_then(|link| link.isbn.clone()));
    let pages = number_of_pages(&about["numberOfPages"]).or_else(|| {
        let mut counts = editions.iter();
        counts.find_map(|edition| number_of_pages(&edition["numberOfPages"]))
    });
    let mut covers = pictures(&about["image"], page_url);
    covers.extend(address(
        &meta(page, &["og:image", "og:image:url"]),
        page_url,
    ));
    let mut book = json!({});
    if let Some(number) = number {
        book["isbn"] = number.into();
    }
    if let Some(pages) = pages {
        book["pages"] = pages.into();
    }
    book["coverUrls"] = unique(covers).into();
    let some = |text: String| (!text.is_empty()).then_some(text);
    Some(PageBook {
        book,
        title: some(words(about["name"].as_str().unwrap_or_default())),
        author: some(unique(names(&about["author"])).join(", ")),
    })
}

/// Whether a page is a check for robots in the book page's place.
pub fn is_challenge(title: &str) -> bool {
    static CHALLENGE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:human verification|robot check|just a moment|attention required|access denied|are you a (?:human|robot)|security check|captcha)\b")
            .expect("a valid pattern")
    });
    CHALLENGE.is_match(&words(title))
}
