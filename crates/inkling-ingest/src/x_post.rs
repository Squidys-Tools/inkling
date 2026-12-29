//! What X says about one post through its public oEmbed endpoint.
//!
//! The post's page is a shell for a signed-out visitor, so the author and words come from
//! oEmbed. Its markup is untrusted and is only read for text, never kept.

use scraper::{ElementRef, Html, Node, Selector};
use serde::Deserialize;
use url::Url;

/// A link to a single post on X.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XPostLink {
    pub url: String,
    pub id: String,
    /// Absent from `/i/status/…` links.
    pub handle: Option<String>,
}

/// The words and author of a post.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XPost {
    pub author_name: Option<String>,
    pub author_handle: Option<String>,
    pub author_url: Option<String>,
    pub text: String,
    /// Midnight UTC of the day X shows, as RFC 3339.
    pub published_date: Option<String>,
}

#[derive(Deserialize)]
struct OEmbed {
    html: String,
    author_name: Option<String>,
    author_url: Option<String>,
}

/// Reads `raw` as a link to one post. Profiles, searches and other sites are not posts.
#[must_use]
pub fn parse_x_post(raw: &str) -> Option<XPostLink> {
    let mut url = Url::parse(raw.trim()).ok()?;
    let host = url.host_str()?;
    let is_x = [
        "x.com",
        "www.x.com",
        "twitter.com",
        "www.twitter.com",
        "mobile.twitter.com",
    ]
    .contains(&host);
    if !is_x || !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() {
        return None;
    }
    let segments: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    let status = segments
        .iter()
        .position(|s| s.eq_ignore_ascii_case("status"))
        .filter(|at| *at >= 1)?;
    let id = (*segments.get(status + 1)?).to_owned();
    if id.len() > 30 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let handle = (!segments[0].eq_ignore_ascii_case("i")).then(|| segments[status - 1].to_owned());
    url.set_fragment(None);
    Some(XPostLink {
        url: url.into(),
        id,
        handle,
    })
}

/// Where X answers with `post`'s embed.
#[must_use]
pub fn x_post_oembed_url(post: &XPostLink) -> String {
    let mut url = String::from("https://publish.x.com/oembed?omit_script=1&dnt=1&url=");
    url.extend(url::form_urlencoded::byte_serialize(post.url.as_bytes()));
    url
}

/// Reads an oEmbed answer for `post`. `None` when it holds no post.
#[must_use]
pub fn read_x_post(post: &XPostLink, json: &[u8]) -> Option<XPost> {
    let answer: OEmbed = serde_json::from_slice(json).ok()?;
    let document = Html::parse_fragment(&answer.html);
    let quote = document
        .select(&selector("blockquote.twitter-tweet")?)
        .next()?;
    let text = quote
        .select(&selector("p")?)
        .next()
        .map_or_else(String::new, words);
    let status = format!("/status/{}", post.id);
    let published_date = quote
        .select(&selector("a[href]")?)
        .find(|link| link.attr("href").is_some_and(|href| href.contains(&status)))
        .and_then(|link| calendar_day(&words(link)));
    let author_handle = answer
        .author_url
        .as_deref()
        .and_then(|url| Url::parse(url).ok())
        .and_then(|url| {
            let handle = url.path_segments()?.find(|s| !s.is_empty())?.to_owned();
            (handle != "i").then_some(handle)
        })
        .or_else(|| post.handle.clone());
    Some(XPost {
        author_name: answer.author_name.filter(|name| !name.trim().is_empty()),
        author_handle,
        author_url: answer.author_url,
        text,
        published_date,
    })
}

fn selector(css: &str) -> Option<Selector> {
    Selector::parse(css).ok()
}

/// The text under `element`, with its line breaks and no runs of spaces.
fn words(element: ElementRef<'_>) -> String {
    let mut text = String::new();
    for node in element.descendants() {
        match node.value() {
            Node::Text(part) => text.push_str(&part.replace('\n', " ")),
            Node::Element(tag) if tag.name() == "br" => text.push('\n'),
            _ => {}
        }
    }
    let lines: Vec<String> = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    lines.join("\n").trim().to_owned()
}

/// `March 21, 2006` as that day.
fn calendar_day(text: &str) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let mut parts = text.split([' ', ',']).filter(|part| !part.is_empty());
    let month = parts.next()?;
    let month = MONTHS.iter().position(|name| *name == month)? + 1;
    let day: u8 = parts.next()?.parse().ok()?;
    let year: u16 = parts.next()?.parse().ok()?;
    (parts.next().is_none() && (1..=31).contains(&day))
        .then(|| format!("{year:04}-{month:02}-{day:02}T00:00:00.000Z"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_post_links_on_x_are_posts() {
        let post = parse_x_post("https://x.com/jack/status/20#reply").expect("post");
        assert_eq!(post.url, "https://x.com/jack/status/20");
        assert_eq!(post.handle.as_deref(), Some("jack"));
        assert_eq!(
            parse_x_post("https://twitter.com/i/web/status/20")
                .expect("post")
                .handle,
            None
        );
        for other in [
            "https://x.com/jack",
            "https://x.com/jack/status/abc",
            "https://example.com/jack/status/20",
            "https://x.com.example.com/jack/status/20",
        ] {
            assert_eq!(parse_x_post(other), None, "{other}");
        }
    }

    #[test]
    fn an_oembed_answer_gives_the_author_words_and_day() {
        let post = parse_x_post("https://x.com/i/status/301").expect("post");
        let json = br#"{
            "html": "<blockquote class=\"twitter-tweet\"><p lang=\"en\">Tide tables,<br>annotated &amp; dated</p>&mdash; Mara Okafor (@mara_okafor) <a href=\"https://x.com/mara_okafor/status/301\">October 3, 2026</a></blockquote><script>x()</script>",
            "author_name": "Mara Okafor",
            "author_url": "https://x.com/mara_okafor"
        }"#;
        let read = read_x_post(&post, json).expect("read");
        assert_eq!(read.author_name.as_deref(), Some("Mara Okafor"));
        assert_eq!(read.author_handle.as_deref(), Some("mara_okafor"));
        assert_eq!(read.text, "Tide tables,\nannotated & dated");
        assert_eq!(
            read.published_date.as_deref(),
            Some("2026-10-03T00:00:00.000Z")
        );
        assert_eq!(read_x_post(&post, br#"{"html":"<p>not a post</p>"}"#), None);
    }
}
