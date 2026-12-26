//! What a page may play: `packages/ingestion/src/embeds.ts`, which the renderer holds shown pages
//! to as well.

use super::markup::Markup;
use super::video::{asked, segments, vimeo_id, youtube_id};
use super::{address, words};
use ego_tree::NodeId;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::LazyLock;
use url::Url;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Frame,
    Video,
    Audio,
}

struct Embed {
    provider: &'static str,
    source: String,
    frame: String,
}

fn provider(host: &str) -> Option<&'static str> {
    Some(match host {
        "youtube.com"
        | "www.youtube.com"
        | "youtube-nocookie.com"
        | "www.youtube-nocookie.com"
        | "youtu.be" => "youtube",
        "vimeo.com" | "www.vimeo.com" | "player.vimeo.com" => "vimeo",
        "loom.com" | "www.loom.com" => "loom",
        "open.spotify.com" => "spotify",
        "soundcloud.com" | "w.soundcloud.com" => "soundcloud",
        "player.twitch.tv" => "twitch",
        _ => return None,
    })
}

fn frame(url: &Url, provider: &str) -> Option<String> {
    let host = url.host_str()?;
    let path = segments(url);
    let query = url
        .query()
        .map(|query| format!("?{query}"))
        .unwrap_or_default();
    match provider {
        "youtube" => {
            let id = match path[..] {
                [id] if host == "youtu.be" => id.to_string(),
                _ if host == "youtu.be" => return None,
                _ if url.path() == "/watch" => asked(url, "v")?,
                ["shorts" | "embed" | "live" | "v", id] => id.to_string(),
                _ => return None,
            };
            let id = youtube_id(&id)?;
            Some(format!("https://www.youtube-nocookie.com/embed/{id}"))
        }
        "vimeo" => {
            let id = vimeo_id(path.last()?)?;
            Some(format!("https://player.vimeo.com/video/{id}"))
        }
        "loom" => match path[..] {
            // Percent signs are escaped again, as `encodeURIComponent` escapes them.
            ["share" | "embed", id] => {
                let id: String = url::form_urlencoded::byte_serialize(id.as_bytes()).collect();
                Some(format!("https://www.loom.com/embed/{id}"))
            }
            _ => None,
        },
        "spotify" => match path[..] {
            [kind @ ("album" | "artist" | "audiobook" | "episode" | "playlist" | "show"
            | "track"), id]
                if id.bytes().all(|b| b.is_ascii_alphanumeric()) =>
            {
                Some(format!("https://open.spotify.com/embed/{kind}/{id}"))
            }
            _ => None,
        },
        "soundcloud" => (host == "w.soundcloud.com" && url.path() == "/player/")
            .then(|| format!("https://w.soundcloud.com/player/{query}")),
        "twitch" => (asked(url, "channel").is_some() || asked(url, "video").is_some())
            .then(|| format!("https://player.twitch.tv{}{query}", url.path())),
        _ => None,
    }
}

/// A frame passes only as a known player on its provider's own host. Sound and film pass only as
/// a file from a host that is no provider.
fn embed(source: &str, kind: Kind, page_url: &str) -> Option<Embed> {
    static MEDIA: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\.(?:m3u8|mp3|mp4|ogg|oga|ogv|webm)(?:$|[?#])").expect("a valid pattern")
    });
    let source = address(source, page_url)?;
    let url = Url::parse(&source).ok()?;
    let provider = provider(url.host_str()?);
    if kind == Kind::Frame {
        let provider = provider?;
        let frame = frame(&url, provider)?;
        return Some(Embed {
            provider,
            source,
            frame,
        });
    }
    (provider.is_none() && MEDIA.is_match(&source)).then(|| Embed {
        provider: "direct",
        frame: source.clone(),
        source,
    })
}

/// Keeps an element's links to addresses out on the web, and what it plays to the list above.
pub fn keep_to_policy(page: &mut Markup, node: NodeId, page_url: &str) {
    for name in ["href", "xlink:href", "src", "poster", "cite"] {
        let Some(held) = page.attribute(node, name).filter(|held| !held.is_empty()) else {
            continue;
        };
        match address(held, page_url) {
            Some(url) => page.set_attribute(node, name, &url),
            None => page.remove_attributes(node, |held| held == name),
        }
    }
    let tag = page.tag(node).to_string();
    let source = page.attribute(node, "src").map(String::from);
    if tag == "iframe" {
        let embed = source.and_then(|source| embed(&source, Kind::Frame, page_url));
        let Some(embed) = embed else {
            page.remove(node);
            return;
        };
        page.set_attribute(node, "src", &embed.frame);
        page.set_attribute(node, "loading", "lazy");
        page.set_attribute(node, "referrerpolicy", "no-referrer");
        page.remove_attributes(node, |name| matches!(name, "allow" | "allowfullscreen"));
        return;
    }
    let above = page.parent(node).map_or("", |parent| page.tag(parent));
    let is_source = tag == "source" && matches!(above, "video" | "audio");
    if !matches!(tag.as_str(), "video" | "audio") && !is_source {
        return;
    }
    let kind = if tag == "audio" || above == "audio" {
        Kind::Audio
    } else {
        Kind::Video
    };
    if source.is_some_and(|source| !source.is_empty() && embed(&source, kind, page_url).is_none()) {
        if is_source {
            page.remove(node);
        } else {
            page.remove_attributes(node, |name| name == "src");
        }
    }
}

/// Every player on the page that passes, once each.
pub fn collect(page: &Markup, page_url: &str) -> Vec<Value> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    let mut add = |source: Option<&str>, kind: Kind, title: Option<String>| {
        let Some(embed) = source.and_then(|source| embed(source, kind, page_url)) else {
            return;
        };
        let kind = match kind {
            Kind::Frame => "iframe",
            Kind::Video => "video",
            Kind::Audio => "audio",
        };
        if !seen.insert(format!("{kind}:{}", embed.frame)) {
            return;
        }
        let mut embed = json!({
            "kind": kind,
            "provider": embed.provider,
            "sourceUrl": embed.source,
            "embedUrl": embed.frame,
        });
        if let Some(title) = title {
            embed["title"] = title.into();
        }
        found.push(embed);
    };
    for selector in [
        "iframe[src], video[src], audio[src]",
        "video[poster], video source[src], audio source[src]",
    ] {
        for node in page.all(selector) {
            let above = page.parent(node).map_or("", |parent| page.tag(parent));
            let kind = match page.tag(node) {
                "iframe" => Kind::Frame,
                "audio" => Kind::Audio,
                "source" if above == "audio" => Kind::Audio,
                _ => Kind::Video,
            };
            let title = page.attribute(node, "title");
            let title = title.or_else(|| page.attribute(node, "aria-label"));
            let title = title.map(words).filter(|title| !title.is_empty());
            add(page.attribute(node, "src"), kind, title);
        }
    }
    for node in page.all("meta[property], meta[name]") {
        if matches!(
            super::meta_name(page, node).as_str(),
            "og:video" | "og:video:url" | "twitter:player"
        ) {
            add(page.attribute(node, "content"), Kind::Frame, None);
        }
    }
    found
}
