//! Links to a video's own page: `packages/ingestion/src/video-links.ts` and `ingestVideoLink`.

use super::{address, given_text, Answer, Limits, Loader};
use crate::text::trim;
use serde_json::{json, Value};
use std::time::Duration;
use url::form_urlencoded::byte_serialize;
use url::Url;

pub struct Video {
    provider: &'static str,
    name: &'static str,
    frame: String,
    poster: Option<String>,
}

pub fn youtube_id(id: &str) -> Option<&str> {
    let is_id = (6..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    is_id.then_some(id)
}

pub fn vimeo_id(id: &str) -> Option<&str> {
    let is_id = (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit());
    is_id.then_some(id)
}

pub fn segments(url: &Url) -> Vec<&str> {
    let path = url.path().split('/');
    path.filter(|segment| !segment.is_empty()).collect()
}

pub fn asked(url: &Url, name: &str) -> Option<String> {
    let mut pairs = url.query_pairs();
    let (_, value) = pairs.find(|(held, _)| held == name)?;
    Some(value.into_owned())
}

/// The frame is built from the video's id alone, so no other part of the link reaches it.
pub fn video(source_url: &str) -> Option<Video> {
    let url = Url::parse(trim(source_url)).ok()?;
    let is_plain = url.scheme() == "https"
        && url.username().is_empty()
        && url.password().unwrap_or_default().is_empty()
        && url.port().is_none();
    if !is_plain {
        return None;
    }
    let host = url.host_str()?;
    let segments = segments(&url);
    let youtube = |id: &str| {
        youtube_id(id).map(|id| Video {
            provider: "youtube",
            name: "YouTube",
            frame: format!("https://www.youtube-nocookie.com/embed/{id}"),
            poster: Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")),
        })
    };
    match host.strip_suffix('.').unwrap_or(host) {
        "youtu.be" => youtube(segments.first()?),
        "youtube.com"
        | "www.youtube.com"
        | "m.youtube.com"
        | "youtube-nocookie.com"
        | "www.youtube-nocookie.com" => match segments[..] {
            _ if url.path() == "/watch" => youtube(&asked(&url, "v")?),
            ["shorts" | "embed" | "live" | "v", id, ..] => youtube(id),
            _ => None,
        },
        "vimeo.com" | "www.vimeo.com" | "player.vimeo.com" => {
            let is_named = segments
                .iter()
                .any(|one| matches!(*one, "video" | "channels" | "groups" | "ondemand"));
            let id = segments
                .last()
                .filter(|_| segments.len() == 1 || is_named)?;
            vimeo_id(id).map(|id| Video {
                provider: "vimeo",
                name: "Vimeo",
                frame: format!("https://player.vimeo.com/video/{id}"),
                poster: None,
            })
        }
        _ => None,
    }
}

pub fn read(source_url: &str, video: &Video, load: Loader<'_>) -> Answer {
    let asked: String = byte_serialize(trim(source_url).as_bytes()).collect();
    // Neither provider answers `/oembed.json` on its own host.
    let about = match video.provider {
        "youtube" => format!("https://www.youtube.com/oembed?format=json&url={asked}"),
        _ => format!("https://vimeo.com/api/oembed.json?url={asked}"),
    };
    let limits = Limits {
        within: Duration::from_secs(4),
        ..Limits::default()
    };
    let about = load.json(&about, &limits);
    let name = video.name;
    let title = given_text(&about["title"]).unwrap_or_else(|| format!("{name} video"));
    let author = given_text(&about["author_name"]).unwrap_or_default();
    let poster = about["thumbnail_url"].as_str();
    let poster = poster.and_then(|url| address(url, source_url));
    let poster = poster.or_else(|| video.poster.clone());
    let description = if author.is_empty() {
        format!("{name} video")
    } else {
        format!("{name} · {author}")
    };
    Ok(json!({
        "sourceUrl": source_url,
        "fetchedUrl": source_url,
        "canonicalUrl": source_url,
        "title": title,
        "description": description,
        "author": author,
        "publishedDate": Value::Null,
        "html": "",
        "text": title,
        "imageUrls": Vec::from_iter(poster),
        "imageDimensions": [],
        "safeEmbeds": [{
            "kind": "iframe",
            "provider": video.provider,
            "sourceUrl": trim(source_url),
            "embedUrl": video.frame,
            "title": title,
        }],
        "extractor": "fallback",
    }))
}
