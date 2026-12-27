//! Posts on X, from the page and the embed X serves without an account: `ingestXPost`, `x-post.ts`
//! and `x-post-page.ts` in `packages/ingestion/src`.
//!
//! Adapted from xeet (https://github.com/rauchg/xeet), Apache-2.0: the payload reading in
//! crates/xeet-resolve/src/post.rs and the picture sizes in crates/xeet-resolve/src/media.rs.

use super::video::segments;
use super::{address, article, dates, given_text, Limits, Loader};
use crate::text::{read_json, trim};
use chrono::{DateTime, Local, NaiveTime};
use fancy_regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Duration;
use url::{form_urlencoded, Url};

/// X serves its page's data to a browser without an account, not to a bot.
const BROWSER: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/151.0.0.0 Safari/537.36";

pub struct Link {
    url: String,
    id: String,
    handle: Option<String>,
}

pub fn link(url: &str) -> Option<Link> {
    let mut url = Url::parse(trim(url)).ok()?;
    let is_x = matches!(
        url.host_str()?,
        "x.com" | "www.x.com" | "twitter.com" | "www.twitter.com" | "mobile.twitter.com"
    );
    if !is_x || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    url.set_fragment(None);
    let path = segments(&url);
    let status = path
        .iter()
        .position(|one| one.eq_ignore_ascii_case("status"))?;
    let id = path.get(status + 1).filter(|_| status > 0)?;
    if id.len() > 30 || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let is_unnamed = path[0].eq_ignore_ascii_case("i");
    Some(Link {
        id: id.to_string(),
        handle: (!is_unnamed).then(|| path[status - 1].to_string()),
        url: url.to_string(),
    })
}

/// `None` when X answers neither with the post nor with its embed: the page may still say something.
pub fn read(source_url: &str, link: &Link, load: Loader<'_>) -> Option<Value> {
    let asked = form_urlencoded::Serializer::new(String::new())
        .append_pair("url", source_url)
        .append_pair("omit_script", "1")
        .append_pair("dnt", "1")
        .append_pair("maxwidth", "550")
        .append_pair("theme", "light")
        .finish();
    let embed = format!("https://publish.x.com/oembed?{asked}");
    let embed = embedded(link, &load.json(&embed, &Limits::default()));
    let rich = from_pages(link, load);
    if embed.is_none() && rich.is_none() {
        return None;
    }
    let mut post = embed.unwrap_or_else(|| {
        object(json!({ "provider": "x", "postUrl": link.url, "postId": link.id }))
    });
    post.extend(rich.unwrap_or_default());
    let given = |name: &str| post.get(name).and_then(Value::as_str).unwrap_or_default();
    let author = given("authorName");
    let text = match given("text") {
        "" if author.is_empty() => "X post".to_string(),
        "" => format!("{author} post"),
        text => text.to_string(),
    };
    let title = if author.is_empty() {
        "X post".to_string()
    } else {
        format!("{author}'s post")
    };
    let searched = search_text(&post);
    Some(json!({
        "sourceUrl": source_url,
        "fetchedUrl": source_url,
        "canonicalUrl": given("postUrl"),
        "title": title,
        "description": text,
        "author": author,
        "publishedDate": post.get("publishedDate"),
        "html": given("embedHtml"),
        // Search finds a post by its quote, card, poll and descriptions too.
        "text": if searched.is_empty() { &text } else { &searched },
        "imageUrls": [],
        "imageDimensions": [],
        "safeEmbeds": [],
        "extractor": "fallback",
        "social": post,
    }))
}

type Fields = Map<String, Value>;

/// The fields that have a value.
fn object(value: Value) -> Fields {
    match value {
        Value::Object(fields) => fields,
        _ => Fields::new(),
    }
}

/// Adds those of `fields` that are not null.
fn add(to: &mut Fields, fields: Value) {
    let known = object(fields)
        .into_iter()
        .filter(|(_, value)| !value.is_null());
    to.extend(known);
}

fn embedded(link: &Link, about: &Value) -> Option<Fields> {
    let html = given_text(&about["html"])?;
    let page = article::clean(&html, &link.url);
    let quote = page.first("blockquote.twitter-tweet")?;
    let text = page.first_in(quote, "p").map(|text| page.words(text));
    let status = format!("/status/{}", link.id);
    let date = page.all_in(quote, "a").into_iter().find(|link| {
        page.attribute(*link, "href")
            .is_some_and(|url| url.contains(&status))
    });
    // The link's text is a day and no more, which is kept as that day in UTC.
    let date = date.and_then(|date| dates::parse(&page.words(date)));
    let date = date.map(|date| {
        let day = date.with_timezone(&Local).date_naive();
        dates::iso(day.and_time(NaiveTime::MIN).and_utc())
    });
    let author_url = given_text(&about["author_url"]).and_then(|url| address(&url, &link.url));
    let handle = author_url.as_deref().and_then(|url| {
        let url = Url::parse(url).ok()?;
        let handle = *segments(&url).first()?;
        (handle != "i").then(|| handle.to_string())
    });
    let body = page.body()?;
    let mut post = Fields::new();
    add(
        &mut post,
        json!({
            "provider": "x",
            "postUrl": link.url,
            "postId": link.id,
            "embedHtml": page.inner_html(body),
            "authorName": given_text(&about["author_name"]),
            "authorUrl": author_url,
            "authorHandle": handle.or_else(|| link.handle.clone()),
            "text": text.unwrap_or_default(),
        }),
    );
    post.insert("publishedDate".into(), date.into());
    let width = Some(&about["width"]).filter(|width| width.is_number());
    post.insert("width".into(), width.cloned().unwrap_or_default());
    Some(post)
}

/// Without an account X often answers with a page that has no post in it, or not at all.
fn from_pages(link: &Link, load: Loader<'_>) -> Option<Fields> {
    let is_handle = |handle: &&String| {
        (1..=15).contains(&handle.len())
            && handle
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    };
    // Its own address is asked first, which saves a redirect.
    let handles = link.handle.iter().filter(is_handle).map(String::as_str);
    let limits = Limits {
        within: Duration::from_secs(8),
        agent: Some(BROWSER),
        hosts: Some(&["x.com", "www.x.com"]),
    };
    handles.chain(["i"]).find_map(|handle| {
        let url = format!("https://x.com/{handle}/status/{}", link.id);
        let page = load.page(&url, &limits).ok()?;
        from_page(&page.html?, &link.id)
    })
}

/// Follows `path`, and gives null where it ends early.
fn at<'a>(value: &'a Value, path: &[&str]) -> &'a Value {
    path.iter().fold(value, |value, name| &value[*name])
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| !text.is_empty())
}

fn number(value: &Value) -> Option<f64> {
    let number = match value {
        Value::String(text) if trim(text).is_empty() => Some(0.0),
        Value::String(text) => trim(text).parse().ok(),
        value => value.as_f64(),
    };
    number.filter(|number| number.is_finite())
}

/// As JavaScript writes it, without a fraction when there is none.
fn plain(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() < 9e15 {
        json!(number as i64)
    } else {
        json!(number)
    }
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The page's own data is JSON written inside of texts of its scripts.
fn quoted<'a>(html: &'a str, needle: &str) -> Vec<&'a str> {
    let mut found = Vec::new();
    let mut quotes = html.match_indices('"').map(|(at, _)| at);
    while let Some(start) = quotes.next() {
        let is_escaped = |at: usize| {
            let before = html.as_bytes()[..at].iter().rev();
            before.take_while(|byte| **byte == b'\\').count() % 2 == 1
        };
        let Some(end) = quotes.find(|at| !is_escaped(*at)) else {
            break;
        };
        let candidate = &html[start + 1..end];
        if candidate.contains(needle) {
            found.push(candidate);
        }
    }
    found
}

fn walk(value: &Value, found: &mut Vec<Value>) {
    match value {
        Value::Array(values) => values.iter().for_each(|value| walk(value, found)),
        Value::Object(fields) => {
            let has_text = !at(value, &["details", "full_text"]).is_null();
            if value["__typename"] == "Tweet" && value["rest_id"].is_string() && has_text {
                found.push(value.clone());
            }
            fields.values().for_each(|value| walk(value, found));
        }
        _ => {}
    }
}

const NOTE: [&str; 4] = ["note_tweet", "note_tweet_results", "result", "text"];
const USER: [&str; 3] = ["core", "user_results", "result"];

/// A page repeats a post, some copies without its writer or its pictures. The fullest one wins.
fn richness(post: &Value) -> usize {
    let length = |path: &[&str]| text(at(post, path)).map_or(0, |text| text.chars().count());
    let is_present =
        |value: &Value| !value.is_null() && !value.as_object().is_some_and(Map::is_empty);
    let user = at(post, &USER);
    let label = [
        "identity_profile_labels_highlighted_label",
        "label",
        "description",
    ];
    let is_shaped = |value: &Value| is_present(&value["profile_image_shape"]);
    let score = |has: bool, worth: usize| if has { worth } else { 0 };
    length(&["details", "full_text"])
        + length(&NOTE)
        + list(&post["media_entities2"]).len() * 64
        + score(is_shaped(post) || is_shaped(user), 512)
        + score(is_present(at(user, &label)), 512)
        + score(is_present(at(user, &["avatar", "image_url"])), 256)
        + score(is_present(&user["verification"]), 256)
        + score(is_present(&user["core"]), 256)
        + score(is_present(&post["counts"]), 128)
}

fn fill(into: &mut Fields, from: &Fields) {
    for (name, value) in from {
        match (into.get_mut(name), value) {
            (Some(Value::Object(held)), Value::Object(value)) => fill(held, value),
            (Some(held), _) if !held.is_null() => {}
            _ => {
                into.insert(name.clone(), value.clone());
            }
        }
    }
}

/// The copies are one post, so this only gives back what a slim one left out.
fn mend(into: &mut Value, from: &Value) {
    if into["profile_image_shape"].is_null() && !from["profile_image_shape"].is_null() {
        into["profile_image_shape"] = from["profile_image_shape"].clone();
    }
    let Value::Object(user) = at(from, &USER) else {
        return;
    };
    let mut held = into;
    for name in USER {
        held = &mut held[name];
        if !held.is_object() {
            *held = json!({});
        }
    }
    if let Value::Object(held) = held {
        fill(held, user);
    }
}

fn posts(html: &str) -> Vec<Value> {
    let mut posts: Vec<Value> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    for candidate in quoted(html, "full_text") {
        let inner = read_json(format!("\"{candidate}\"").as_bytes()).ok();
        let inner = inner.as_ref().and_then(Value::as_str);
        let Some(value) = inner.and_then(|inner| read_json(inner.as_bytes()).ok()) else {
            continue;
        };
        let mut found = Vec::new();
        walk(&value, &mut found);
        for mut post in found {
            let Some(id) = text(&post["rest_id"]).map(String::from) else {
                continue;
            };
            let Some(place) = places.get(&id) else {
                places.insert(id, posts.len());
                posts.push(post);
                continue;
            };
            let held = &mut posts[*place];
            if richness(&post) > richness(held) {
                std::mem::swap(held, &mut post);
            }
            mend(held, &post);
        }
    }
    posts
}

/// `&amp;` in the data's texts is an ampersand.
fn decoded(text: &str) -> String {
    static ENTITY: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)&(#x[0-9a-f]{1,6}|#[0-9]{1,7}|[a-z]{2,8});")
            .expect("a valid pattern")
    });
    let decoded = ENTITY.replace_all(text, |found: &regex::Captures<'_>| {
        let name = found[1].to_ascii_lowercase();
        let code = match name.strip_prefix("#x") {
            Some(digits) => u32::from_str_radix(digits, 16).ok(),
            None => name
                .strip_prefix('#')
                .and_then(|digits| digits.parse().ok()),
        };
        let letter = match name.as_str() {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ => code.filter(|code| *code > 0).and_then(char::from_u32),
        };
        letter.map_or_else(|| found[0].to_string(), String::from)
    });
    decoded.into_owned()
}

struct Short<'a> {
    short: &'a str,
    whole: Option<&'a str>,
    shown: Option<&'a str>,
}

fn shortened(post: &Value) -> Vec<Short<'_>> {
    let note = at(
        post,
        &["note_tweet", "note_tweet_results", "result", "entity_set"],
    );
    [&post["url_entities"], &note["urls"], &note["url_entities"]]
        .into_iter()
        .flat_map(list)
        .filter_map(|entry| {
            Some(Short {
                short: text(&entry["url"])?,
                whole: text(&entry["expanded_url"]),
                shown: text(&entry["display_url"]),
            })
        })
        .collect()
}

/// Where a part of the text starts and ends, counted as JavaScript counts.
fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The text as X shows it: short links by what they lead to, without a last one that only leads
/// to the quoted post or this one's own pictures. The entities are places in what it answers.
fn linked(
    raw: &str,
    links: &[Short<'_>],
    is_hidden: impl Fn(&str) -> bool,
) -> (String, Vec<Value>) {
    static SHORT: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"https?://t\.co/[A-Za-z0-9]+").expect("a valid pattern")
    });
    static MARKED: LazyLock<[(&str, Regex); 3]> =
        LazyLock::new(|| {
            [
            ("mention", r"(?<![A-Za-z0-9_@＠])[@＠]([A-Za-z0-9_]{1,15})(?![A-Za-z0-9_@＠])"),
            (
                "hashtag",
                r"(?<![\p{L}\p{N}_&#＃/])[#＃]([\p{L}\p{M}\p{N}_]*[\p{L}\p{M}][\p{L}\p{M}\p{N}_]*)",
            ),
            (
                "cashtag",
                r"(?<![A-Za-z0-9_$])\$([A-Za-z]{1,6}(?:[._][A-Za-z]{1,2})?)(?![A-Za-z0-9_])",
            ),
        ]
        .map(|(kind, pattern)| (kind, Regex::new(pattern).expect("a valid pattern")))
        });
    let end = |text: &str| {
        let kept = trim(&format!(".{text}")).len() - 1;
        kept
    };
    let source = &raw[..end(raw)];
    let mut shown = String::new();
    let mut found: Vec<(usize, usize, &str, Option<String>)> = Vec::new();
    let mut last = 0;
    for link in SHORT.find_iter(source) {
        shown.push_str(&source[last..link.start()]);
        last = link.end();
        let entity = links.iter().find(|entity| entity.short == link.as_str());
        let whole = entity.and_then(|entity| entity.whole);
        if last == source.len() && whole.is_some_and(&is_hidden) {
            shown.truncate(end(&shown));
            continue;
        }
        let start = shown.len();
        let name = entity.and_then(|entity| entity.shown).or(whole);
        shown.push_str(name.unwrap_or(link.as_str()));
        let whole = whole.unwrap_or(link.as_str()).to_string();
        found.push((start, shown.len(), "url", Some(whole)));
    }
    shown.push_str(&source[last..]);
    let answer = trim(&shown).to_string();
    let leading = shown.len() - trim(&format!("{shown}.")).len() + 1;
    for (start, end, ..) in &mut found {
        *start = start.saturating_sub(leading);
        *end = end.saturating_sub(leading);
    }
    let urls = found.len();
    for (kind, pattern) in MARKED.iter() {
        for mark in pattern.find_iter(&answer).flatten() {
            let (start, end) = (mark.start(), mark.end());
            if found[..urls]
                .iter()
                .all(|url| end <= url.0 || start >= url.1)
            {
                found.push((start, end, kind, None));
            }
        }
    }
    found.sort_by_key(|(start, ..)| *start);
    let entities = found.into_iter().map(|(start, end, kind, url)| {
        let place = |at: usize| units(answer.get(..at).unwrap_or(&answer));
        let mut entity = json!({ "kind": kind, "start": place(start), "end": place(end) });
        if let Some(url) = url {
            entity["url"] = url.into();
        }
        entity
    });
    let entities = entities.collect();
    (answer, entities)
}

/// A long post has its whole text as a note, all of which is kept for search to find.
fn post_text(post: &Value) -> String {
    if let Some(note) = text(at(post, &NOTE)) {
        return decoded(note);
    }
    let whole: Vec<char> = text(at(post, &["details", "full_text"]))
        .unwrap_or_default()
        .chars()
        .collect();
    let range = list(at(post, &["details", "display_text_range"]));
    let place = |at: usize| {
        range
            .get(at)
            .and_then(number)
            .map(|place| place.max(0.0) as usize)
    };
    let start = place(0).unwrap_or(0).min(whole.len());
    let end = place(1).unwrap_or(whole.len()).max(start).min(whole.len());
    decoded(&whole[start..end].iter().collect::<String>())
}

/// Whether `url` is the post with this id, or one of its pictures.
fn leads_to(url: &str, id: &str, is_media: bool) -> bool {
    let after = if is_media {
        "/(?:photo|video)/"
    } else {
        "(?:[/?#]|$)"
    };
    let pattern = format!(r"(?i)^https://(?:[\w-]+\.)?(?:x|twitter)\.com/[^/]+/status/{id}{after}");
    regex::Regex::new(&pattern).is_ok_and(|pattern| pattern.is_match(url))
}

fn add_text(to: &mut Fields, post: &Value, is_hidden: impl Fn(&str) -> bool) {
    let (text, entities) = linked(&post_text(post), &shortened(post), is_hidden);
    to.insert("text".into(), text.into());
    if !entities.is_empty() {
        to.insert("entities".into(), entities.into());
    }
}

/// A picture at one of the sizes X keeps.
fn sized(url: &str, size: &str) -> Option<String> {
    let mut parsed = Url::parse(url).ok().filter(|url| url.scheme() == "https")?;
    if parsed.host_str() != Some("pbs.twimg.com") {
        return Some(url.to_string());
    }
    let path = parsed.path().to_string();
    let lower = path.to_ascii_lowercase();
    let ending = [".jpg", ".jpeg", ".png", ".webp"];
    let ending = ending.iter().find(|ending| lower.ends_with(**ending));
    parsed.set_path(&path[..path.len() - ending.map_or(0, |ending| ending.len())]);
    let held: Vec<(String, String)> = parsed.query_pairs().into_owned().collect();
    let held = held
        .iter()
        .filter(|(name, _)| name != "format" && name != "name");
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(held)
        .append_pair("format", "jpg")
        .append_pair("name", size)
        .finish();
    parsed.set_query(Some(&query));
    Some(parsed.into())
}

/// A face: `_normal` is 48 pixels wide and `_x96` is 96.
fn face(url: &str, size: &str) -> Option<String> {
    static FACE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)^(.*?)(?:_normal|_bigger|_mini|_x96|_reasonably_small|_200x200|_400x400)(\.(?:jpe?g|png|webp))$")
            .expect("a valid pattern")
    });
    match FACE.captures(url) {
        Some(parts) => Some(format!("{}{size}{}", &parts[1], &parts[2])),
        None => sized(url, if size == "_x96" { "96x96" } else { "48x48" }),
    }
}

fn add_writer(to: &mut Fields, post: &Value, size: &str) {
    let user = at(post, &USER);
    let picture = text(at(user, &["avatar", "image_url"]));
    let is_square = [user, post]
        .iter()
        .any(|held| held["profile_image_shape"] == "Square");
    let verified = match text(at(user, &["verification", "verified_type"])) {
        Some("Business") => Some("business"),
        Some("Government") => Some("government"),
        _ if *at(user, &["verification", "is_blue_verified"]) == true => Some("blue"),
        _ => None,
    };
    add(
        to,
        json!({
            "authorName": text(at(user, &["core", "name"])).map(decoded),
            "authorHandle": text(at(user, &["core", "screen_name"])),
            "verified": verified,
            "avatarUrl": picture.and_then(|picture| face(picture, size)),
            "squareAvatar": is_square.then_some(true),
        }),
    );
}

/// `small` is wide enough for a card, and the original can be 8192 pixels wide.
fn pictures(post: &Value) -> Vec<Value> {
    let pictures = list(&post["media_entities2"]).iter().filter_map(|entry| {
        let side = |name: &str| number(&entry["original_info"][name]).filter(|side| *side != 0.0);
        let mut picture = json!({
            "kind": match entry["type"].as_str() {
                Some("video") => "video",
                Some("animated_gif") => "gif",
                _ => "photo",
            },
            "url": sized(text(&entry["media_url_https"])?, "small")?,
            "width": plain(side("width")?),
            "height": plain(side("height")?),
        });
        if let Some(alt) = text(&entry["ext_alt_text"]) {
            picture["alt"] = decoded(alt).into();
        }
        let length = number(&entry["video_info"]["duration_millis"]).filter(|length| *length > 0.0);
        if let Some(length) = length {
            picture["durationSeconds"] = plain(length / 1000.0);
        }
        Some(picture)
    });
    pictures.take(4).collect()
}

fn card(post: &Value) -> &Value {
    let card = &post["card"];
    if card["legacy"].is_object() {
        &card["legacy"]
    } else {
        card
    }
}

/// A card's values are a list of keys and values on the page, and a map elsewhere.
fn bound<'a>(card: &'a Value, name: &str) -> &'a Value {
    match &card["binding_values"] {
        Value::Array(values) => {
            let value = values.iter().find(|value| value["key"] == name);
            value.map_or(&Value::Null, |value| &value["value"])
        }
        values => &values[name],
    }
}

fn bound_text(card: &Value, name: &str) -> Option<String> {
    text(&bound(card, name)["string_value"]).map(decoded)
}

fn poll(post: &Value) -> Option<Value> {
    let card = card(post);
    if !text(&card["name"])?.starts_with("poll") {
        return None;
    }
    let choices = (1..=4).map_while(|at| {
        let label = bound_text(card, &format!("choice{at}_label"))?;
        let label = trim(&label).to_string();
        let votes = bound_text(card, &format!("choice{at}_count"));
        let votes = votes.and_then(|votes| number(&votes.into())).unwrap_or(0.0);
        (!label.is_empty()).then_some((label, votes))
    });
    let choices: Vec<_> = choices.collect();
    if choices.len() < 2 {
        return None;
    }
    let has_votes = choices.iter().any(|(_, votes)| *votes > 0.0);
    let choices = choices.into_iter().map(|(label, votes)| {
        if has_votes {
            json!({ "label": label, "votes": plain(votes) })
        } else {
            json!({ "label": label })
        }
    });
    let mut poll = json!({
        "choices": Value::from_iter(choices),
        "final": bound(card, "counts_are_final")["boolean_value"] == true,
    });
    let ends = bound_text(card, "end_datetime_utc").and_then(|ends| dates::parse(&ends));
    if let Some(ends) = ends {
        poll["endsAt"] = dates::iso(ends).into();
    }
    Some(poll)
}

fn link_card(post: &Value, links: &[Short<'_>]) -> Option<Value> {
    let card = card(post);
    let name = text(&card["name"])?;
    let is_large = match name {
        "summary" => false,
        "summary_large_image" | "player" => true,
        _ => return None,
    };
    let short = bound_text(card, "card_url").or_else(|| text(&card["url"]).map(String::from));
    let known = links
        .iter()
        .find(|link| Some(link.short) == short.as_deref());
    let is_short = |url: &&str| {
        let url = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"));
        url.is_some_and(|url| url.starts_with("t.co/"))
    };
    let url = known
        .and_then(|link| link.whole)
        .or_else(|| short.as_deref().filter(|url| !is_short(url)))
        .or_else(|| links.last()?.whole)?;
    let parsed = Url::parse(url).ok()?;
    let sizes: &[&str] = if is_large {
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
    let picture = sizes
        .iter()
        .map(|name| &bound(card, name)["image_value"])
        .find(|picture| text(&picture["url"]).is_some());
    let domain = bound_text(card, "vanity_url").or_else(|| bound_text(card, "domain"));
    let mut found = Fields::new();
    add(
        &mut found,
        json!({
            "url": url,
            "domain": domain.or_else(|| parsed.host_str().map(String::from)),
            "title": bound_text(card, "title"),
            "description": bound_text(card, "description"),
        }),
    );
    if let Some(picture) = picture {
        if let Some(url) = picture["url"].as_str().and_then(|url| sized(url, "small")) {
            add(
                &mut found,
                json!({
                    "imageUrl": url,
                    "imageWidth": number(&picture["width"]).map(plain),
                    "imageHeight": number(&picture["height"]).map(plain),
                }),
            );
        }
    }
    found.insert("large".into(), is_large.into());
    Some(found.into())
}

fn created(post: &Value) -> Value {
    let created = number(at(post, &["details", "created_at_ms"]));
    let created = created.and_then(|at| DateTime::from_timestamp_millis(at as i64));
    created.map(dates::iso).into()
}

/// X keeps a quoted post in either of two places, with a stub in the other.
fn quoted_post(post: &Value) -> Option<Value> {
    let held = ["quoted_tweet_results", "nested_quoted_tweet_results"];
    let held = held.map(|name| &post[name]["result"]);
    let quoted = match held.map(Value::is_object) {
        [true, true] if richness(held[1]) > richness(held[0]) => held[1],
        [true, _] => held[0],
        [_, true] => held[1],
        _ => return None,
    };
    let id = text(&quoted["rest_id"])?;
    let mut found = Fields::new();
    found.insert("postId".into(), id.into());
    add_writer(&mut found, quoted, "_normal");
    let handle = found
        .get("authorHandle")
        .and_then(Value::as_str)
        .unwrap_or("i");
    let url = format!("https://x.com/{handle}/status/{id}");
    found.insert("postUrl".into(), url.into());
    add_text(&mut found, quoted, |url| leads_to(url, id, true));
    let pictures = pictures(quoted);
    if !pictures.is_empty() {
        found.insert("media".into(), pictures.into());
    }
    found.insert("publishedDate".into(), created(quoted));
    Some(found.into())
}

/// All that the page says of the post `id`, or `None` when it has no such post.
fn from_page(html: &str, id: &str) -> Option<Fields> {
    let posts = posts(html);
    let post = posts.iter().find(|post| post["rest_id"] == id)?;
    let quote = quoted_post(post);
    let quoted_id = quote.as_ref().and_then(|quote| quote["postId"].as_str());
    let mut found = Fields::new();
    add_writer(&mut found, post, "_x96");
    if let Some(handle) = found.get("authorHandle").and_then(Value::as_str) {
        let url = format!("https://x.com/{handle}");
        found.insert("authorUrl".into(), url.into());
    }
    add_text(&mut found, post, |url| {
        leads_to(url, id, true) || quoted_id.is_some_and(|id| leads_to(url, id, false))
    });
    found.insert("publishedDate".into(), created(post));
    let pictures = pictures(post);
    let has_link_card = pictures.is_empty() && quote.is_none();
    let reply = |first: &[&str], second: &str| {
        text(at(post, first))
            .or_else(|| text(&post["details"][second]))
            .map(String::from)
    };
    let mut reply_to = Fields::new();
    add(
        &mut reply_to,
        json!({
            "postId": reply(&["reply_to_results", "rest_id"], "in_reply_to_status_id_str"),
            "handle": reply(
                &["reply_to_user_results", "result", "core", "screen_name"],
                "in_reply_to_screen_name",
            ),
        }),
    );
    add(
        &mut found,
        json!({
            "media": (!pictures.is_empty()).then_some(pictures),
            "quote": quote,
            "linkCard": has_link_card.then(|| link_card(post, &shortened(post))).flatten(),
            "poll": poll(post),
            "replyTo": (!reply_to.is_empty()).then_some(reply_to),
        }),
    );
    Some(found)
}

fn search_text(post: &Fields) -> String {
    let post = Value::Object(post.clone());
    let quote = &post["quote"];
    let joined = |values: &[&Value]| {
        let values = values.iter().filter_map(|value| text(value));
        values.collect::<Vec<_>>().join(" ")
    };
    let alts = |of: &Value| {
        let alts = list(&of["media"])
            .iter()
            .map(|picture| joined(&[&picture["alt"]]));
        alts.collect::<Vec<_>>()
    };
    let handle = text(&quote["authorHandle"]).map(|handle| format!("@{handle}"));
    let handle = handle.map_or(Value::Null, Value::from);
    let card = &post["linkCard"];
    let mut parts = vec![joined(&[&post["text"]])];
    parts.extend(alts(&post));
    parts.push(joined(&[&quote["authorName"], &handle, &quote["text"]]));
    parts.extend(alts(quote));
    parts.push(joined(&[
        &card["title"],
        &card["description"],
        &card["domain"],
    ]));
    let choices = list(&post["poll"]["choices"]).iter();
    parts.extend(choices.map(|choice| joined(&[&choice["label"]])));
    parts.retain(|part| !trim(part).is_empty());
    parts.join("\n\n")
}
