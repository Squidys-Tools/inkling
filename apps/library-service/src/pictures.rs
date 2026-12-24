//! The pictures of a saved page or post: which it shows, and which the library has its own copy
//! of. Follows `packages/ingestion/src/article-images.ts` and `x-post-media.ts`.

use crate::text::{decode_entities, trim};
use base64::prelude::{Engine, BASE64_STANDARD};
use regex::Regex;
use serde_json::{Map, Value};
use std::sync::LazyLock;
use url::Url;

const MOST_IN_A_PAGE: usize = 24;
const MOST_IN_A_POST: usize = 4;

/// Bytes as the worker's answers carry them.
pub fn bytes(encoded: &Value) -> Result<Vec<u8>, String> {
    BASE64_STANDARD
        .decode(encoded.as_str().unwrap_or_default())
        .map_err(|_| "the worker's answer could not be read".to_string())
}

/// The file extension the bytes' own header names, or `None` when they are no card image.
pub fn extension(bytes: &[u8]) -> Option<&'static str> {
    let at =
        |from: usize, signature: &[u8]| bytes.get(from..).is_some_and(|b| b.starts_with(signature));
    if at(0, b"\xff\xd8\xff") {
        Some("jpg")
    } else if at(0, b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if at(0, b"GIF8") {
        Some("gif")
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        Some("webp")
    } else if at(4, b"ftypavif") || at(4, b"ftypavis") {
        Some("avif")
    } else {
        None
    }
}

/// A picture's address, normalized the way the reader looks its library copy up.
fn address(value: &str, page: Option<&Url>) -> Option<String> {
    let value = trim(value);
    if value.is_empty() || value.starts_with('#') {
        return None;
    }
    let mut url = match page {
        Some(page) => page.join(value),
        None => Url::parse(value),
    }
    .ok()?;
    let plain = matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|host| !host.is_empty());
    url.set_fragment(None);
    plain.then(|| url.to_string())
}

/// Where a saved page's pictures have library copies: their addresses, and the paths.
pub fn local(metadata: &Value) -> Map<String, Value> {
    let mut local = metadata["localImages"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    local.retain(|_, path| path.is_string());
    local
}

/// The picture a card draws for a saved page.
pub fn lead(metadata: &Value) -> Option<String> {
    metadata["imageUrls"]
        .as_array()?
        .iter()
        .find_map(|url| address(url.as_str()?, None))
}

static TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)<!--.*?-->|<([a-zA-Z][^\s/>]*)((?:"[^"]*"|'[^']*'|[^'">])*)>"#)
        .expect("a valid pattern")
});
static SOURCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)([^\s"'>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?"#)
        .expect("a valid pattern")
});

/// The `src` of every `<img>`. The HTML was sanitized and written out again when it was saved,
/// so its tags are whole.
fn sources(html: &str) -> impl Iterator<Item = String> + '_ {
    TAG.captures_iter(html)
        .filter(|tag| {
            tag.get(1)
                .is_some_and(|name| name.as_str().eq_ignore_ascii_case("img"))
        })
        .filter_map(|tag| {
            let attributes = tag.get(2)?.as_str();
            let source = SOURCE
                .captures_iter(attributes)
                .find(|attribute| attribute[1].eq_ignore_ascii_case("src"))?;
            let value = (2..=4).find_map(|group| source.get(group))?;
            Some(decode_entities(value.as_str()).into_owned())
        })
}

/// The pictures a saved page shows with no library copy yet, the card's first.
pub fn missing_from_page(metadata: &Value) -> Vec<String> {
    let page = metadata["sourceUrl"].as_str().filter(|url| !url.is_empty());
    let inline = metadata["html"].as_str().into_iter().flat_map(|html| {
        sources(html).filter_map(|source| match page.map(Url::parse) {
            Some(Ok(page)) => address(&source, Some(&page)),
            Some(Err(_)) => None,
            None => address(&source, None),
        })
    });
    let mut shown: Vec<String> = Vec::new();
    for url in lead(metadata).into_iter().chain(inline) {
        if shown.len() == MOST_IN_A_PAGE {
            break;
        }
        if !shown.contains(&url) {
            shown.push(url);
        }
    }
    let local = local(metadata);
    shown.retain(|url| !local.contains_key(url));
    shown
}

/// Every place a post shows a picture, as pointers to its URL and to where its copy's path goes.
fn places(post: &Value) -> Vec<(String, String, String)> {
    let place = |slot: &str, at: &str, url: &str, path: &str| {
        (
            slot.to_string(),
            format!("{at}/{url}"),
            format!("{at}/{path}"),
        )
    };
    let mut places = vec![place("avatar", "", "avatarUrl", "avatarPath")];
    let media = |list: &Value, slot: &str, at: &str| -> Vec<_> {
        let count = list.as_array().map_or(0, Vec::len).min(MOST_IN_A_POST);
        (0..count)
            .map(|index| {
                place(
                    &format!("{slot}{index}"),
                    &format!("{at}/{index}"),
                    "url",
                    "path",
                )
            })
            .collect()
    };
    places.extend(media(&post["media"], "media-", "/media"));
    places.push(place("quote-avatar", "/quote", "avatarUrl", "avatarPath"));
    places.extend(media(
        &post["quote"]["media"],
        "quote-media-",
        "/quote/media",
    ));
    places.push(place("card", "/linkCard", "imageUrl", "imagePath"));
    places
}

fn at<'a>(post: &'a Value, pointer: &str) -> Option<&'a str> {
    post.pointer(pointer)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

/// The post's pictures with no library copy yet: the place of each, and its URL.
pub fn of_post(post: &Value) -> Vec<(String, String)> {
    places(post)
        .into_iter()
        .filter(|(_, _, path)| at(post, path).is_none())
        .filter_map(|(slot, url, _)| Some((slot, at(post, &url)?.to_string())))
        .collect()
}

/// Records a stored copy, where its place still shows the URL it came from.
pub fn keep_in_post(post: &mut Value, slot: &str, url: &str, stored: &str) {
    let Some((_, _, path)) = places(post)
        .into_iter()
        .find(|(name, shown, _)| name == slot && at(post, shown) == Some(url))
    else {
        return;
    };
    let (parent, name) = path.rsplit_once('/').unwrap_or_default();
    if let Some(Value::Object(fields)) = post.pointer_mut(parent) {
        fields.insert(name.to_string(), stored.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_page_shows_its_pictures_once_with_the_cards_first() {
        let page = json!({
            "sourceUrl": "https://example.com/a/page",
            "imageUrls": ["nonsense", "https://example.com/lead.png#top"],
            "html": r##"<p title="a > b"><img alt="x > y" data-src="/no.png" src="../one.png?a=1&amp;b=2">
              <IMG src='/lead.png'><img src=two.png/><!-- <img src="/hidden.png"> -->
              <img src="data:image/png;base64,AA"><img src="#here"><img><image src="/not.png">
              <img src="https://me:secret@example.com/three.png">"##,
            "localImages": { "https://example.com/a/two.png/": "two.png" },
        });
        assert_eq!(
            missing_from_page(&page),
            [
                "https://example.com/lead.png",
                "https://example.com/one.png?a=1&b=2"
            ]
        );
    }
}
