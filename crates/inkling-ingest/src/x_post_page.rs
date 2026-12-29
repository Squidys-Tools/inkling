//! The picture of a post on X, which its embed does not carry. It is read from the data X
//! puts in the post's own page. The page is untrusted and nothing of it is kept.
//!
//! The reading of that data is adapted from xeet (<https://github.com/rauchg/xeet>), Apache-2.0.

use serde_json::Value;
use url::Url;

use crate::XPostLink;

/// X puts a post's data in the page it serves a browser, and not in the one it serves a bot.
pub const X_PAGE_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) \
    AppleWebKit/537.36 (KHTML, like Gecko) Chrome/151.0.0.0 Safari/537.36";

/// Where `post`'s page is. Its own address comes first, which saves a redirect.
#[must_use]
pub fn x_post_page_urls(post: &XPostLink) -> Vec<String> {
    let handle = post.handle.as_deref().filter(|handle| {
        (1..=15).contains(&handle.len())
            && handle
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    });
    handle
        .into_iter()
        .chain(["i"])
        .map(|handle| format!("https://x.com/{handle}/status/{}", post.id))
        .collect()
}

/// The first picture of the post `id`, or the poster of its video, from its page. A card
/// sized copy, and only from X's own picture host.
#[must_use]
pub fn x_post_picture(html: &str, id: &str) -> Option<String> {
    // The data is JSON written inside a script's string.
    strings_containing(html, "media_entities2")
        .filter_map(|text| serde_json::from_str::<String>(&format!("\"{text}\"")).ok())
        .filter_map(|data| serde_json::from_str::<Value>(&data).ok())
        .find_map(|data| picture_in(&data, id))
}

/// The contents of the quoted strings of `html` that hold `needle`.
fn strings_containing<'a>(html: &'a str, needle: &'a str) -> impl Iterator<Item = &'a str> {
    let mut quotes = html.match_indices('"').map(|(at, _)| at);
    std::iter::from_fn(move || {
        let start = quotes.next()?;
        let is_escaped = |at: usize| {
            let before = html.as_bytes()[..at].iter().rev();
            before.take_while(|byte| **byte == b'\\').count() % 2 == 1
        };
        let end = quotes.find(|at| !is_escaped(*at))?;
        Some(&html[start + 1..end])
    })
    .filter(move |text| text.contains(needle))
}

/// A page repeats a post, some copies without its pictures, and holds other posts too.
fn picture_in(value: &Value, id: &str) -> Option<String> {
    match value {
        Value::Array(values) => values.iter().find_map(|value| picture_in(value, id)),
        Value::Object(fields) => {
            let own = (value["__typename"] == "Tweet" && value["rest_id"] == id)
                .then(|| value["media_entities2"][0]["media_url_https"].as_str())
                .flatten()
                .and_then(card_sized);
            own.or_else(|| fields.values().find_map(|value| picture_in(value, id)))
        }
        _ => None,
    }
}

/// `small` is wide enough for a card, and an original can be 8192 pixels wide.
fn card_sized(raw: &str) -> Option<String> {
    let mut url = Url::parse(raw).ok()?;
    if url.scheme() != "https" || url.host_str() != Some("pbs.twimg.com") {
        return None;
    }
    let path = url.path().to_owned();
    let stem = path
        .rsplit_once('.')
        .filter(|(_, ending)| matches!(*ending, "jpg" | "jpeg" | "png" | "webp"))
        .map_or(path.as_str(), |(stem, _)| stem);
    url.set_path(stem);
    url.set_query(Some("format=jpg&name=small"));
    Some(url.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Every account and post here is invented.
    fn page(data: &Value) -> String {
        let data = serde_json::to_string(&data.to_string()).expect("script string");
        format!(
            r#"<html><head><script>self.__a = {data};</script></head>
            <body>"media_entities2" is not data here</body></html>"#
        )
    }

    fn tweet(id: &str, pictures: &[&str]) -> Value {
        let pictures: Vec<Value> = pictures
            .iter()
            .map(|url| json!({ "type": "photo", "media_url_https": url }))
            .collect();
        json!({ "__typename": "Tweet", "rest_id": id, "media_entities2": pictures })
    }

    #[test]
    fn a_post_gives_its_own_first_picture_at_card_size() {
        let html = page(&json!({ "data": [
            tweet("9", &["https://pbs.twimg.com/media/other.jpg"]),
            tweet("101", &[]),
            tweet("101", &[
                "https://pbs.twimg.com/media/heron.png",
                "https://pbs.twimg.com/media/second.jpg",
            ]),
        ]}));
        assert_eq!(
            x_post_picture(&html, "101").as_deref(),
            Some("https://pbs.twimg.com/media/heron?format=jpg&name=small")
        );
    }

    #[test]
    fn nothing_is_taken_without_a_picture_from_x() {
        for data in [
            tweet("101", &[]),
            tweet("101", &["https://elsewhere.example/a.jpg"]),
            tweet("101", &["http://pbs.twimg.com/media/a.jpg"]),
            tweet("9", &["https://pbs.twimg.com/media/other.jpg"]),
        ] {
            assert_eq!(x_post_picture(&page(&data), "101"), None, "{data}");
        }
        assert_eq!(x_post_picture("<html>\"media_entities2", "101"), None);
    }

    #[test]
    fn a_page_is_asked_for_by_name_first() {
        let post = crate::parse_x_post("https://x.com/mara_okafor/status/101").expect("post");
        assert_eq!(
            x_post_page_urls(&post),
            [
                "https://x.com/mara_okafor/status/101",
                "https://x.com/i/status/101"
            ]
        );
    }
}
