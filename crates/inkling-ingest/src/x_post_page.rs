//! What a post on X shows that its embed does not carry: its pictures, its author's picture,
//! who it replies to, the post it quotes, its link preview and its poll. They are read from the data X puts in the post's own page, which is untrusted and
//! only read for these.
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
    let handle = post.handle.as_deref().filter(|handle| is_handle(handle));
    handle
        .into_iter()
        .chain(["i"])
        .map(|handle| format!("https://x.com/{handle}/status/{}", post.id))
        .collect()
}

/// What the post's page says beside its words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XPostPage {
    /// Its pictures, in X's order.
    pub pictures: Vec<XPicture>,
    pub quote: Option<XQuote>,
    /// The poll's choices, in X's order. Empty without a poll.
    pub poll: Vec<XPollChoice>,
    /// A small copy of the author's profile picture, from X's own host.
    pub avatar: Option<String>,
    /// Businesses have square profile pictures, and everyone else round ones.
    pub square_avatar: bool,
    /// How X says the author is verified: `blue`, `business` or `government`.
    pub verified: Option<&'static str>,
    /// The handle of the account the post replies to.
    pub reply_to: Option<String>,
    pub link: Option<XLink>,
}

/// The preview X draws of a page a post links to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XLink {
    pub url: String,
    pub domain: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub picture: Option<String>,
    /// The picture spans the preview rather than sitting beside its words.
    pub large: bool,
}

/// The post another one quotes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XQuote {
    pub author_name: Option<String>,
    pub author_handle: Option<String>,
    pub verified: Option<&'static str>,
    pub text: String,
    pub pictures: Vec<XPicture>,
}

/// A card sized copy of a photo, or of a video's or GIF's poster, from X's own host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XPicture {
    pub kind: XPictureKind,
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XPictureKind {
    Photo,
    Video,
    Gif,
}

impl XPictureKind {
    /// The name a saved post keeps it under.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Photo => "photo",
            Self::Video => "video",
            Self::Gif => "gif",
        }
    }
}

/// As many pictures as a post on X can hold.
const MAX_PICTURES: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XPollChoice {
    pub label: String,
    pub votes: u64,
}

/// Reads what the page says of the post `id`. All empty when the page has no such post.
#[must_use]
pub fn read_x_post_page(html: &str, id: &str) -> XPostPage {
    // The data is JSON written inside a script's string.
    let data: Vec<Value> = strings_containing(html, "full_text")
        .filter_map(|text| serde_json::from_str::<String>(&format!("\"{text}\"")).ok())
        .filter_map(|data| serde_json::from_str::<Value>(&data).ok())
        .collect();
    // A page repeats a post, some copies without its pictures or its quote.
    let mut copies = Vec::new();
    for data in &data {
        find_copies(data, id, &mut copies);
    }
    XPostPage {
        pictures: copies
            .iter()
            .map(|post| pictures(post))
            .find(|pictures| !pictures.is_empty())
            .unwrap_or_default(),
        quote: fullest(copies.iter().filter_map(|post| quote(post))),
        poll: copies
            .iter()
            .map(|post| poll(post))
            .find(|choices| !choices.is_empty())
            .unwrap_or_default(),
        avatar: copies.iter().find_map(|post| avatar(post)),
        square_avatar: copies.iter().any(|post| square_avatar(post)),
        verified: copies
            .iter()
            .find_map(|post| verified(&post["core"]["user_results"]["result"])),
        reply_to: copies.iter().find_map(|post| reply_to(post)),
        link: copies.iter().find_map(|post| link(post)),
    }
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

fn find_copies<'a>(value: &'a Value, id: &str, copies: &mut Vec<&'a Value>) {
    match value {
        Value::Array(values) => values
            .iter()
            .for_each(|value| find_copies(value, id, copies)),
        Value::Object(fields) => {
            if value["__typename"] == "Tweet" && value["rest_id"] == id {
                copies.push(value);
            }
            fields
                .values()
                .for_each(|value| find_copies(value, id, copies));
        }
        _ => {}
    }
}

fn pictures(post: &Value) -> Vec<XPicture> {
    post["media_entities2"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|media| {
            let kind = match media["type"].as_str() {
                Some("video") => XPictureKind::Video,
                Some("animated_gif") => XPictureKind::Gif,
                _ => XPictureKind::Photo,
            };
            let url = card_sized(media["media_url_https"].as_str()?)?;
            Some(XPicture { kind, url })
        })
        .take(MAX_PICTURES)
        .collect()
}

/// X serves profile pictures at sizes named after their address; `x96` is sharp on a card.
fn avatar(post: &Value) -> Option<String> {
    let user = &post["core"]["user_results"]["result"];
    let mut url = Url::parse(user["avatar"]["image_url"].as_str()?).ok()?;
    if url.scheme() != "https" || url.host_str() != Some("pbs.twimg.com") {
        return None;
    }
    let path = url.path().replace("_normal.", "_x96.");
    url.set_path(&path);
    Some(url.into())
}

fn square_avatar(post: &Value) -> bool {
    let user = &post["core"]["user_results"]["result"];
    [user, post]
        .iter()
        .any(|holder| holder["profile_image_shape"] == "Square")
}

/// A business or government mark says more than the paid one, so it wins.
fn verified(user: &Value) -> Option<&'static str> {
    let held = &user["verification"];
    match held["verified_type"].as_str() {
        Some("Business") => Some("business"),
        Some("Government") => Some("government"),
        _ => (held["is_blue_verified"] == true).then_some("blue"),
    }
}

fn reply_to(post: &Value) -> Option<String> {
    post["reply_to_user_results"]["result"]["core"]["screen_name"]
        .as_str()
        .or_else(|| post["details"]["in_reply_to_screen_name"].as_str())
        .filter(|handle| is_handle(handle))
        .map(ToOwned::to_owned)
}

fn is_handle(handle: &str) -> bool {
    (1..=15).contains(&handle.len())
        && handle
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// The post's card, which holds its poll or its link preview.
fn card(post: &Value) -> &Value {
    let card = &post["card"];
    if card["legacy"].is_object() {
        &card["legacy"]
    } else {
        card
    }
}

/// A card's values are a list of keys and values here, and a map elsewhere.
fn bound<'a>(card: &'a Value, name: &str) -> Option<&'a Value> {
    let values = &card["binding_values"];
    match values.as_array() {
        Some(list) => Some(&list.iter().find(|value| value["key"] == name)?["value"]),
        None => values.get(name),
    }
}

fn bound_text<'a>(card: &'a Value, name: &str) -> Option<&'a str> {
    bound(card, name)?["string_value"].as_str()
}

fn link(post: &Value) -> Option<XLink> {
    let card = card(post);
    let name = card["name"].as_str()?;
    if !matches!(name, "summary" | "summary_large_image" | "player") {
        return None;
    }
    // The card names the link by its short form.
    let short = bound_text(card, "card_url").or_else(|| card["url"].as_str());
    let links: Vec<&Value> = post["url_entities"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    let url = links
        .iter()
        .find(|link| link["url"].as_str() == short)
        .or_else(|| links.last())
        .and_then(|link| link["expanded_url"].as_str())
        .or(short)?;
    let url = Url::parse(url)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))?;
    let large = name != "summary";
    let keys: &[&str] = if large {
        &[
            "summary_photo_image_large",
            "photo_image_full_size_large",
            "player_image_large",
            "thumbnail_image_large",
        ]
    } else {
        &[
            "thumbnail_image_large",
            "thumbnail_image",
            "summary_photo_image_large",
        ]
    };
    let said = |name: &str| {
        bound_text(card, name)
            .map(|text| decoded(text.trim()))
            .filter(|text| !text.is_empty())
    };
    Some(XLink {
        domain: said("vanity_url")
            .or_else(|| said("domain"))
            .or_else(|| url.host_str().map(ToOwned::to_owned))?,
        title: said("title"),
        description: said("description"),
        picture: keys
            .iter()
            .find_map(|key| card_sized(bound(card, key)?["image_value"]["url"].as_str()?)),
        large,
        url: url.into(),
    })
}

/// The first of the copies of a quoted post that has the most pictures.
fn fullest(copies: impl Iterator<Item = XQuote>) -> Option<XQuote> {
    copies.reduce(|kept, next| {
        if next.pictures.len() > kept.pictures.len() {
            next
        } else {
            kept
        }
    })
}

/// X keeps a quoted post in either of two places, with a stub in the other.
fn quote(post: &Value) -> Option<XQuote> {
    let places = ["quoted_tweet_results", "nested_quoted_tweet_results"]
        .into_iter()
        .map(|place| &post[place]["result"])
        .filter_map(|quoted| {
            let text = words(quoted);
            let user = &quoted["core"]["user_results"]["result"]["core"];
            let named = |key: &str| user[key].as_str().map(decoded).filter(|v| !v.is_empty());
            (!text.is_empty()).then(|| XQuote {
                author_name: named("name"),
                author_handle: named("screen_name"),
                verified: verified(&quoted["core"]["user_results"]["result"]),
                text,
                pictures: pictures(quoted),
            })
        });
    fullest(places)
}

/// A post's words as X shows them: its short links written out, and without a last one that
/// only leads to its own picture or the post it quotes.
fn words(post: &Value) -> String {
    let note = &post["note_tweet"]["note_tweet_results"]["result"];
    let whole = &post["details"]["full_text"];
    let Some(raw) = note["text"].as_str().or_else(|| whole.as_str()) else {
        return String::new();
    };
    let links: Vec<&Value> = [
        &post["url_entities"],
        &note["entity_set"]["urls"],
        &note["entity_set"]["url_entities"],
    ]
    .into_iter()
    .filter_map(Value::as_array)
    .flatten()
    .collect();
    let mut text = raw.to_owned();
    for link in &links {
        let shown = link["display_url"]
            .as_str()
            .or_else(|| link["expanded_url"].as_str());
        if let (Some(short), Some(shown)) = (link["url"].as_str(), shown) {
            text = text.replace(short, shown);
        }
    }
    let kept = text.trim_end();
    let kept = kept
        .rsplit_once(char::is_whitespace)
        .filter(|(_, last)| last.starts_with("https://t.co/"))
        .map_or(kept, |(before, _)| before);
    decoded(kept.trim())
}

/// The data's texts are written as markup.
fn decoded(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn poll(post: &Value) -> Vec<XPollChoice> {
    let card = card(post);
    if !card["name"]
        .as_str()
        .is_some_and(|name| name.starts_with("poll"))
    {
        return Vec::new();
    }
    (1..=4)
        .map_while(|at| {
            let label = decoded(bound_text(card, &format!("choice{at}_label"))?.trim());
            let votes = bound_text(card, &format!("choice{at}_count"))
                .and_then(|votes| votes.parse().ok())
                .unwrap_or(0);
            (!label.is_empty()).then_some(XPollChoice { label, votes })
        })
        .collect()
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
            <body>"full_text" is not data here</body></html>"#
        )
    }

    fn tweet(id: &str, pictures: &[&str]) -> Value {
        let pictures: Vec<Value> = pictures
            .iter()
            .map(|url| json!({ "type": "photo", "media_url_https": url }))
            .collect();
        json!({
            "__typename": "Tweet",
            "rest_id": id,
            "details": { "full_text": "Heron" },
            "media_entities2": pictures,
        })
    }

    #[test]
    fn a_post_gives_its_own_pictures_at_card_size() {
        let html = page(&json!({ "data": [
            tweet("9", &["https://pbs.twimg.com/media/other.jpg"]),
            tweet("101", &[]),
            tweet("101", &[
                "https://pbs.twimg.com/media/heron.png",
                "https://pbs.twimg.com/media/second.jpg",
            ]),
        ]}));
        let photo = |name: &str| XPicture {
            kind: XPictureKind::Photo,
            url: format!("https://pbs.twimg.com/media/{name}?format=jpg&name=small"),
        };
        assert_eq!(
            read_x_post_page(&html, "101").pictures,
            [photo("heron"), photo("second")]
        );
    }

    #[test]
    fn a_quoted_post_gives_its_pictures_and_says_which_are_videos() {
        let mut post = tweet("101", &[]);
        let media = |kind: &str, name: &str| json!({ "type": kind, "media_url_https": format!("https://pbs.twimg.com/{name}.jpg") });
        let quoted = |pictures: Vec<Value>| {
            json!({ "result": {
                "rest_id": "7",
                "details": { "full_text": "Weir" },
                "media_entities2": pictures,
            } })
        };
        // One copy of the quoted post comes without its pictures.
        post["quoted_tweet_results"] = quoted(Vec::new());
        post["nested_quoted_tweet_results"] = quoted(vec![
            media("video", "clip"),
            media("animated_gif", "loop"),
            media("photo", "a"),
            media("photo", "b"),
            media("photo", "fifth"),
        ]);
        let pictures = read_x_post_page(&page(&post), "101")
            .quote
            .expect("quote")
            .pictures;
        let kinds: Vec<&str> = pictures.iter().map(|p| p.kind.as_str()).collect();
        assert_eq!(kinds, ["video", "gif", "photo", "photo"]);
    }

    #[test]
    fn nothing_is_taken_without_a_picture_from_x() {
        for data in [
            tweet("101", &[]),
            tweet("101", &["https://elsewhere.example/a.jpg"]),
            tweet("101", &["http://pbs.twimg.com/media/a.jpg"]),
            tweet("9", &["https://pbs.twimg.com/media/other.jpg"]),
        ] {
            let read = read_x_post_page(&page(&data), "101");
            assert_eq!(read, XPostPage::default(), "{data}");
        }
        assert_eq!(
            read_x_post_page("<html>\"full_text", "101"),
            XPostPage::default()
        );
    }

    #[test]
    fn a_post_gives_the_words_of_the_post_it_quotes() {
        let mut post = tweet("101", &[]);
        post["quoted_tweet_results"] = json!({ "result": { "rest_id": "7" } });
        post["nested_quoted_tweet_results"] = json!({ "result": {
            "rest_id": "7",
            "details": {
                "full_text": "Tides &amp; mist https://t.co/aB1 https://t.co/pic",
            },
            "url_entities": [
                { "url": "https://t.co/aB1", "display_url": "example.org/tides" },
            ],
            "core": { "user_results": { "result": {
                "core": { "name": "Tomas Rey", "screen_name": "tomas_rey" },
            } } },
        } });
        assert_eq!(
            read_x_post_page(&page(&post), "101").quote,
            Some(XQuote {
                verified: None,
                author_name: Some("Tomas Rey".to_owned()),
                author_handle: Some("tomas_rey".to_owned()),
                text: "Tides & mist example.org/tides".to_owned(),
                pictures: Vec::new(),
            })
        );
    }

    #[test]
    fn a_post_gives_its_polls_choices() {
        let value =
            |key: &str, value: &str| json!({ "key": key, "value": { "string_value": value } });
        let mut post = tweet("101", &[]);
        post["card"] = json!({ "legacy": {
            "name": "poll2choice_text_only",
            "binding_values": [
                value("choice1_label", "Spring"),
                value("choice1_count", "30"),
                value("choice2_label", "Neap"),
            ],
        } });
        let choice = |label: &str, votes| XPollChoice {
            label: label.to_owned(),
            votes,
        };
        assert_eq!(
            read_x_post_page(&page(&post), "101").poll,
            [choice("Spring", 30), choice("Neap", 0)]
        );
    }

    #[test]
    fn a_post_says_how_its_author_is_verified() {
        let read = |held: Value| {
            let mut post = tweet("101", &[]);
            post["core"] = json!({ "user_results": { "result": { "verification": held } } });
            read_x_post_page(&page(&post), "101").verified
        };
        assert_eq!(read(json!({ "is_blue_verified": true })), Some("blue"));
        assert_eq!(
            read(json!({ "verified_type": "Government", "is_blue_verified": true })),
            Some("government")
        );
        assert_eq!(read(json!({ "is_blue_verified": false })), None);
    }

    #[test]
    fn a_post_gives_its_authors_picture_and_whom_it_answers() {
        let mut post = tweet("101", &[]);
        post["core"] = json!({ "user_results": { "result": {
            "avatar": { "image_url": "https://pbs.twimg.com/profile_images/1/mara_normal.jpg" },
            "profile_image_shape": "Square",
        } } });
        post["details"]["in_reply_to_screen_name"] = json!("tomas_rey");
        let read = read_x_post_page(&page(&post), "101");
        assert_eq!(
            read.avatar.as_deref(),
            Some("https://pbs.twimg.com/profile_images/1/mara_x96.jpg")
        );
        assert!(read.square_avatar);
        assert_eq!(read.reply_to.as_deref(), Some("tomas_rey"));
    }

    #[test]
    fn a_post_gives_the_preview_of_its_link() {
        let text =
            |key: &str, value: &str| json!({ "key": key, "value": { "string_value": value } });
        let mut post = tweet("101", &[]);
        post["url_entities"] = json!([
            { "url": "https://t.co/aB1", "expanded_url": "https://example.org/tides" },
        ]);
        post["card"] = json!({ "legacy": {
            "name": "summary_large_image",
            "binding_values": [
                text("card_url", "https://t.co/aB1"),
                text("title", "Tides &amp; weirs"),
                text("vanity_url", "example.org"),
                { "key": "photo_image_full_size_large", "value": { "image_value": {
                    "url": "https://pbs.twimg.com/card_img/1/a?format=png&name=orig",
                } } },
            ],
        } });
        assert_eq!(
            read_x_post_page(&page(&post), "101").link,
            Some(XLink {
                url: "https://example.org/tides".to_owned(),
                domain: "example.org".to_owned(),
                title: Some("Tides & weirs".to_owned()),
                description: None,
                picture: Some(
                    "https://pbs.twimg.com/card_img/1/a?format=jpg&name=small".to_owned()
                ),
                large: true,
            })
        );
        // A link that does not lead to the web has no preview.
        post["url_entities"][0]["expanded_url"] = json!("javascript:x()");
        assert_eq!(read_x_post_page(&page(&post), "101").link, None);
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
