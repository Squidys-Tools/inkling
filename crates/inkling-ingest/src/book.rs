//! What a link or a saved page says about a book: its ISBN, author and cover.

use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::LazyLock;
use url::Url;

static SCRIPTS: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(r#"script[type="application/ld+json"]"#).expect("valid selector")
});
static METAS: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("meta").expect("valid selector"));

/// Where Amazon sells books.
const AMAZON: [&str; 23] = [
    "com", "ca", "com.au", "com.br", "com.mx", "co.uk", "co.jp", "de", "fr", "it", "es", "nl",
    "se", "pl", "in", "sg", "ae", "sa", "com.tr", "com.be", "cn", "eg", "co.za",
];

/// The book a page describes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageBook {
    /// ISBN-13, checksum verified.
    pub isbn: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    /// Pictures the page offers as the cover, best first. Some may be site banners.
    pub covers: Vec<String>,
}

/// Open Library's cover for an ISBN. `default=false` makes a missing one an error rather
/// than a blank picture.
#[must_use]
pub fn open_library_cover_url(isbn: &str) -> String {
    format!("https://covers.openlibrary.org/b/isbn/{isbn}-L.jpg?default=false")
}

/// Whether a picture is shaped like a book's cover. Wider ones are site banners.
#[must_use]
pub fn is_cover_shape(width: u32, height: u32) -> bool {
    u64::from(height) * 5 >= u64::from(width) * 6 && width > 0
}

/// An ISBN-10 or ISBN-13 in any common spelling, as a verified ISBN-13.
#[must_use]
pub fn normalize_isbn(value: &str) -> Option<String> {
    let mut cleaned: String = value
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    for prefix in ["URN:", "ISBN13", "ISBN10", "ISBN", ":"] {
        if cleaned.starts_with(prefix) {
            cleaned.drain(..prefix.len());
        }
    }
    let digits: Vec<u32> = cleaned
        .chars()
        .enumerate()
        .map(|(at, c)| match c {
            'X' if at == 9 => Some(10),
            _ => c.to_digit(10),
        })
        .collect::<Option<_>>()?;
    let check = |first: &[u32]| {
        let sum: u32 = first
            .iter()
            .zip([1, 3].iter().cycle())
            .map(|(d, w)| d * w)
            .sum();
        (10 - sum % 10) % 10
    };
    match digits.len() {
        10 if digits
            .iter()
            .zip((1..=10).rev())
            .map(|(d, w)| d * w)
            .sum::<u32>()
            % 11
            == 0 =>
        {
            let mut first = vec![9, 7, 8];
            first.extend_from_slice(&digits[..9]);
            first.push(check(&first));
            Some(first.iter().map(ToString::to_string).collect())
        }
        13 if (cleaned.starts_with("978") || cleaned.starts_with("979"))
            && check(&digits[..12]) == digits[12] =>
        {
            Some(cleaned)
        }
        _ => None,
    }
}

/// The ISBN a book shop's or catalog's address carries. An Amazon product id is one only
/// for a printed book; a Kindle id says nothing.
#[must_use]
pub fn isbn_in_link(url: &Url) -> Option<String> {
    let host = url.host_str()?.to_ascii_lowercase();
    let host = host
        .strip_prefix("www.")
        .or_else(|| host.strip_prefix("smile."))
        .unwrap_or(&host);
    let parts: Vec<&str> = url.path_segments()?.filter(|p| !p.is_empty()).collect();
    match host {
        "openlibrary.org" => match parts.as_slice() {
            ["isbn", isbn, ..] => normalize_isbn(isbn),
            _ => None,
        },
        "bookshop.org" | "uk.bookshop.org" => {
            let shop = matches!(
                parts.as_slice(),
                ["p", "books", ..] | ["books" | "book" | "a", ..]
            );
            let ean = url.query_pairs().find(|(key, _)| key == "ean");
            shop.then(|| {
                ean.and_then(|(_, value)| normalize_isbn(&value))
                    .or_else(|| normalize_isbn(parts.last()?))
            })
            .flatten()
        }
        _ if host
            .strip_prefix("amazon.")
            .is_some_and(|tld| AMAZON.contains(&tld)) =>
        {
            let product = match parts.iter().position(|part| *part == "dp") {
                Some(at) => parts.get(at + 1),
                None => parts
                    .windows(3)
                    .find(|w| w[0] == "gp" && w[1] == "product")
                    .map(|w| &w[2]),
            }?;
            (product.len() == 10)
                .then(|| normalize_isbn(product))
                .flatten()
        }
        _ => None,
    }
}

fn words(value: &str) -> Option<String> {
    let joined = value.split_whitespace().collect::<Vec<_>>().join(" ");
    (!joined.is_empty()).then_some(joined)
}

/// The names in a JSON-LD `author`: a string, a person, or a list of either.
fn names(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(name) => out.extend(words(name)),
        Value::Array(all) => all.iter().for_each(|one| names(one, out)),
        Value::Object(person) => {
            out.extend(person.get("name").and_then(Value::as_str).and_then(words));
        }
        _ => {}
    }
}

fn pictures(value: &Value, base: Option<&Url>, out: &mut Vec<String>) {
    match value {
        Value::String(raw) => out.extend(web_address(raw, base)),
        Value::Array(all) => all.iter().for_each(|one| pictures(one, base, out)),
        Value::Object(image) => {
            if let Some(url) = image.get("url").or_else(|| image.get("contentUrl")) {
                pictures(url, base, out);
            }
        }
        _ => {}
    }
}

fn web_address(raw: &str, base: Option<&Url>) -> Option<String> {
    let raw = raw.trim();
    let url = Url::parse(raw)
        .ok()
        .or_else(|| base?.join(raw).ok())
        .filter(|url| matches!(url.scheme(), "http" | "https"))?;
    (!raw.is_empty()).then(|| url.into())
}

/// The first schema.org `Book` in a JSON-LD block.
fn find_book(value: &Value, base: Option<&Url>, depth: u8) -> Option<PageBook> {
    if depth > 20 {
        return None;
    }
    let node = match value {
        Value::Array(all) => return all.iter().find_map(|one| find_book(one, base, depth + 1)),
        Value::Object(node) => node,
        _ => return None,
    };
    let is_book = |name: &Value| {
        name.as_str()
            .is_some_and(|name| name.rsplit('/').next() == Some("Book"))
    };
    let typed = node.get("@type").is_some_and(|kind| match kind {
        Value::Array(all) => all.iter().any(is_book),
        one => is_book(one),
    });
    if !typed {
        return ["@graph", "mainEntity", "mainEntityOfPage"]
            .iter()
            .find_map(|key| find_book(node.get(*key)?, base, depth + 1));
    }
    let editions = match node.get("workExample") {
        Some(Value::Array(all)) => all.iter().collect(),
        Some(one) => vec![one],
        None => Vec::new(),
    };
    let isbn = std::iter::once(value)
        .chain(editions)
        .find_map(|edition| normalize_isbn(edition.get("isbn")?.as_str()?));
    let mut authors = Vec::new();
    if let Some(author) = node.get("author") {
        names(author, &mut authors);
    }
    authors.dedup();
    let mut covers = Vec::new();
    if let Some(image) = node.get("image") {
        pictures(image, base, &mut covers);
    }
    Some(PageBook {
        isbn,
        title: node.get("name").and_then(Value::as_str).and_then(words),
        author: (!authors.is_empty()).then(|| authors.join(", ")),
        covers,
    })
}

/// The book a page describes, from its schema.org `Book` block, its Open Graph book tags or
/// an ISBN in its address. `known` is whether the address already names a book page.
pub(crate) fn book_on_page(doc: &Html, url: Option<&Url>, known: bool) -> Option<PageBook> {
    let described = doc.select(&SCRIPTS).find_map(|script| {
        let text: String = script.text().collect();
        find_book(&serde_json::from_str(&text).ok()?, url, 0)
    });
    let meta = |wanted: &[&str]| {
        doc.select(&METAS).find_map(|tag| {
            let tag = tag.value();
            let name = tag.attr("property").or_else(|| tag.attr("name"))?;
            wanted
                .contains(&name)
                .then(|| words(tag.attr("content")?))
                .flatten()
        })
    };
    let tagged = meta(&["og:type"])
        .is_some_and(|kind| matches!(kind.to_ascii_lowercase().as_str(), "book" | "books.book"));
    let linked = url.and_then(isbn_in_link);
    if described.is_none() && !tagged && !known && linked.is_none() {
        return None;
    }
    let mut book = described.unwrap_or_default();
    book.isbn = book
        .isbn
        .or_else(|| normalize_isbn(&meta(&["books:isbn", "book:isbn"])?))
        .or(linked);
    if let Some(image) = meta(&["og:image", "og:image:url"]).and_then(|raw| web_address(&raw, url))
        && !book.covers.contains(&image)
    {
        book.covers.push(image);
    }
    Some(book)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(raw: &str) -> Option<String> {
        isbn_in_link(&Url::parse(raw).expect("url"))
    }

    #[test]
    fn isbns_are_checked_and_read_from_shop_links() {
        let isbn = Some("9780306406157".to_owned());
        assert_eq!(normalize_isbn("urn:isbn:0-306-40615-2"), isbn);
        assert_eq!(normalize_isbn("ISBN 978-0-306-40615-7"), isbn);
        assert_eq!(normalize_isbn("9780306406158"), None);
        assert_eq!(normalize_isbn("B08N5WRWNW"), None);
        for raw in [
            "https://www.amazon.co.uk/Some-Book/dp/0306406152/ref=x",
            "https://smile.amazon.com/gp/product/0306406152",
            "https://openlibrary.org/isbn/9780306406157",
            "https://bookshop.org/a/1/9780306406157",
            "https://bookshop.org/p/books/title/1?ean=9780306406157",
        ] {
            assert_eq!(link(raw), isbn, "{raw}");
        }
        assert_eq!(link("https://www.amazon.com/dp/B08N5WRWNW"), None);
        assert_eq!(link("https://example.com/dp/0306406152"), None);
        assert!(is_cover_shape(400, 600));
        assert!(!is_cover_shape(1200, 630));
    }

    #[test]
    fn a_page_that_says_it_is_a_book_gives_its_details() {
        let url = Url::parse("https://press.example/titles/tides").expect("url");
        let doc = Html::parse_document(
            r#"<script type="application/ld+json">{"@graph":[{"@type":"WebPage"},
                {"@type":["Book"],"name":"Tide  Tables","author":[{"name":"Mara Okafor"}],
                 "workExample":{"isbn":"0306406152"},"image":{"url":"/covers/tides.jpg"}}]}</script>
               <meta property="og:image" content="https://press.example/banner.png">"#,
        );
        assert_eq!(
            book_on_page(&doc, Some(&url), false),
            Some(PageBook {
                isbn: Some("9780306406157".to_owned()),
                title: Some("Tide Tables".to_owned()),
                author: Some("Mara Okafor".to_owned()),
                covers: vec![
                    "https://press.example/covers/tides.jpg".to_owned(),
                    "https://press.example/banner.png".to_owned(),
                ],
            })
        );
        let plain = Html::parse_document("<title>Essay</title>");
        assert_eq!(book_on_page(&plain, Some(&url), false), None);
        assert_eq!(
            book_on_page(&plain, Some(&url), true),
            Some(PageBook::default())
        );
    }
}
