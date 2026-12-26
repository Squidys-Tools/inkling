//! What a saved page holds: `packages/ingestion/src/url-ingestion.ts` and what it reads with.

use super::markup::Markup;
use super::{address, book, dates, embeds, json_ld, unique, words, Answer, Limits, Loader};
use super::{meta_name, video, x_post};
use ego_tree::NodeId;
use percent_encoding::percent_decode_str;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::LazyLock;
use url::Url;

pub fn read(source_url: &str, load: Loader<'_>) -> Answer {
    if let Some(video) = video::video(source_url) {
        return video::read(source_url, &video, load);
    }
    if let Some(post) = x_post::link(source_url) {
        if let Some(read) = x_post::read(source_url, &post, load) {
            return Ok(read);
        }
    }
    let book = book::link(source_url);
    let page = match load.page(source_url, &Limits::default()) {
        Ok(page) => page,
        // Book sites often refuse what is no browser. The link still makes a card, whose cover is
        // found by the book's number.
        Err(refused) => {
            return match book.filter(|book| book.isbn.is_some()) {
                Some(book) => Ok(from_link_alone(source_url, &book)),
                None => Err(refused),
            }
        }
    };
    match &page.html {
        Some(html) => article(source_url, &page.url, html, book.as_ref()),
        None => Ok(linked_file(source_url, &page.url, &page.kind)),
    }
}

/// A link straight to a file is titled by the file's name. Only a picture is downloaded, later.
fn linked_file(source_url: &str, url: &str, kind: &str) -> Value {
    let parsed = Url::parse(url).ok();
    let name = parsed.as_ref().map_or("", Url::path);
    let name = name
        .split('/')
        .rfind(|part| !part.is_empty())
        .unwrap_or_default();
    let title = percent_decode_str(name).decode_utf8();
    let title = words(&title.unwrap_or(name.into()));
    let host = parsed.as_ref().and_then(Url::host_str).unwrap_or_default();
    json!({
        "sourceUrl": source_url,
        "fetchedUrl": url,
        "canonicalUrl": url,
        "title": if title.is_empty() { host } else { &title },
        "description": "",
        "author": "",
        "publishedDate": Value::Null,
        "html": "",
        "text": "",
        "imageUrls": if kind.starts_with("image/") { vec![url] } else { Vec::new() },
        "imageDimensions": [],
        "safeEmbeds": [],
        "extractor": "fallback",
    })
}

fn from_link_alone(source_url: &str, book: &book::Link) -> Value {
    let mut file = linked_file(source_url, source_url, "text/html");
    let url = Url::parse(source_url).ok();
    let host = url.as_ref().and_then(Url::host_str).unwrap_or_default();
    file["title"] = book.title.as_deref().unwrap_or(host).into();
    file["book"] = json!({});
    if let Some(isbn) = &book.isbn {
        file["book"]["isbn"] = isbn.as_str().into();
    }
    file["book"]["coverUrls"] = json!([]);
    file
}

/// A name a page gives its writer, once `by` and the like are taken off.
static NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-ZÀ-ÖØ-Þ][0-9A-Za-z_'.&À-ÖØ-Þ-]*(?: [A-ZÀ-ÖØ-Þ][0-9A-Za-z_'.&À-ÖØ-Þ-]*){1,2}$")
        .expect("a valid pattern")
});
static NAME_WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-ZÀ-ÖØ-Þ][0-9A-Za-z_'.&À-ÖØ-Þ-]*$").expect("a valid pattern"));
static BY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:by|written by|recipe by|words by|story by|text by)(?-u:\b)")
        .expect("a valid pattern")
});

fn writer(page: &Markup, node: NodeId, text: &str) -> String {
    let links = page.all_in(node, "a");
    let linked = links.into_iter().map(|link| page.words(link));
    if let Some(name) = linked.into_iter().find(|name| NAME.is_match(name)) {
        return name;
    }
    let Some(by) = BY.find(text) else {
        return String::new();
    };
    let rest = text[by.end()..]
        .split([',', '·', '|', '—', '–', '/'])
        .next();
    let names = rest.unwrap_or_default().split_whitespace();
    let names: Vec<_> = names
        .take_while(|word| NAME_WORD.is_match(word))
        .take(3)
        .collect();
    let name = names.join(" ");
    if NAME.is_match(&name) {
        name
    } else {
        String::new()
    }
}

/// The byline right under the page's heading, which beats what its markup says.
fn visible_byline(page: &Markup) -> (String, Option<String>) {
    let none = (String::new(), None);
    let Some(heading) = page.first("h1") else {
        return none;
    };
    let body = page.body();
    let mut start = heading;
    for _ in 0..2 {
        if page.next(start).is_some() {
            break;
        }
        match page.parent(start) {
            Some(above) if Some(above) != body => start = above,
            _ => return none,
        }
    }
    let after = std::iter::successors(page.next(start), |node| page.next(*node));
    for node in after.take(4) {
        let text = page.words(node);
        if !BY.is_match(&text) {
            continue;
        }
        let author = writer(page, node, &text);
        let time = page.first_in(node, "time");
        let published = time.and_then(|time| {
            let given = page.attribute(time, "datetime").and_then(dates::published);
            given.or_else(|| {
                let words = page.words(time);
                let is_on = words
                    .get(..3)
                    .is_some_and(|on| on.eq_ignore_ascii_case("on "));
                dates::published(if is_on { &words[3..] } else { &words })
            })
        });
        if !author.is_empty() || published.is_some() {
            return (author, published);
        }
    }
    none
}

fn meta(page: &Markup, names: &[&str]) -> Option<String> {
    names.iter().find_map(|name| {
        let node = page.first(&format!(r#"meta[name="{name}"], meta[property="{name}"]"#))?;
        let content = crate::text::trim(page.attribute(node, "content")?);
        (!content.is_empty()).then(|| content.to_string())
    })
}

pub fn document_author(page: &Markup) -> String {
    let marked = meta(page, &["author", "article:author", "byl", "byline"]);
    marked.unwrap_or_else(|| {
        let bylines = r#"[rel="author"], [itemprop="author"], [class*="byline"], [class*="byLine"], [class*="author"], [class*="writer"]"#;
        let named = page.all(bylines).into_iter().map(|node| {
            let text = page.words(node);
            if text.is_empty() { text } else { writer(page, node, &text) }
        });
        named.into_iter().find(|name| !name.is_empty()).unwrap_or_default()
    })
}

/// The width and height that the page gives its pictures.
fn dimensions(page: &Markup, url: &str) -> Vec<Value> {
    let positive = |value: Option<&str>| {
        let value = crate::text::trim(value?);
        book::leading_number(value.strip_prefix('+').unwrap_or(value)).filter(|value| *value > 0)
    };
    let mut found = Vec::new();
    for node in page.all("img[src], source[src], video[poster]") {
        let source = page
            .attribute(node, "src")
            .or_else(|| page.attribute(node, "poster"));
        found.push((
            source.and_then(|source| address(source, url)),
            positive(page.attribute(node, "width")),
            positive(page.attribute(node, "height")),
        ));
    }
    let given = |names: &[&str]| meta(page, names);
    found.push((
        given(&["og:image"]).and_then(|source| address(&source, url)),
        positive(given(&["og:image:width", "twitter:image:width"]).as_deref()),
        positive(given(&["og:image:height", "twitter:image:height"]).as_deref()),
    ));
    let mut seen = HashSet::new();
    let known = found.into_iter().filter_map(|(source, width, height)| {
        let (source, width, height) = (source?, width?, height?);
        seen.insert(source.clone())
            .then(|| json!({ "url": source, "width": width, "height": height }))
    });
    known.collect()
}

fn content_root(page: &Markup) -> Option<NodeId> {
    let roots: Vec<_> = ["article", "main", r#"[role="main"]"#]
        .iter()
        .flat_map(|selector| page.all(selector))
        .collect();
    let mut long = roots
        .iter()
        .filter(|root| page.words(**root).encode_utf16().count() > 80);
    let root = long.next().or_else(|| roots.first()).copied();
    root.or_else(|| page.body())
}

/// Every picture the page names, in its own markup and for those who link to it.
fn picture_urls(page: &Markup, url: &str) -> Vec<String> {
    let mut found = Vec::new();
    for node in page.all("img[src], source[src], video[poster], img[srcset], source[srcset]") {
        let source = page
            .attribute(node, "src")
            .or_else(|| page.attribute(node, "poster"));
        found.extend(source.and_then(|source| address(source, url)));
        let set = page
            .attribute(node, "srcset")
            .unwrap_or_default()
            .split(',');
        let set = set.filter_map(|entry| address(entry.split_whitespace().next()?, url));
        found.extend(set);
    }
    for node in page.all("meta[property], meta[name]") {
        if meta_name(page, node).contains("image") {
            let content = page.attribute(node, "content");
            found.extend(content.and_then(|content| address(content, url)));
        }
    }
    found
}

/// Summary boxes are usually asides, which readers drop. One with a heading and a list is part of
/// the article.
fn keep_summaries(page: &mut Markup) {
    for aside in page.all("aside") {
        let has = |selector| page.first_in(aside, selector).is_some();
        if has("h2, h3, h4") && has("ul, ol") {
            page.rename(aside, "section");
        }
    }
}

/// Keeps scripts, styles, forms and handlers out of what is stored, and resolves its links. The
/// renderer holds what it shows to the same again.
pub fn clean(html: &str, url: &str) -> Markup {
    let mut page = Markup::parse(&format!("<html><head></head><body>{html}</body></html>"));
    for node in page.all("noscript") {
        page.unwrap(node);
    }
    for node in page.all("script, template, style, link, meta, object, embed, form") {
        page.remove(node);
    }
    for node in page.all("*") {
        page.remove_attributes(node, |name| {
            let name = name.to_ascii_lowercase();
            name.starts_with("on")
                || matches!(name.as_str(), "style" | "srcdoc" | "integrity" | "srcset")
        });
        embeds::keep_to_policy(&mut page, node, url);
    }
    page
}

/// The page's title and summary usually come again at the start of its text.
fn clean_headings(page: &mut Markup, title: &str, description: &str) {
    let headings = page.all("h1, h2, h3").into_iter();
    let headings = headings.filter(|heading| !page.is_within(*heading, &["section", "aside"]));
    let headings: Vec<_> = headings.collect();
    let title = words(title).to_lowercase();
    let is_title = |heading: &str| {
        let length = |text: &str| text.encode_utf16().count();
        !heading.is_empty()
            && (heading == title
                || length(heading) >= 4
                    && length(&title) >= 4
                    && (title.starts_with(heading) || heading.starts_with(&title)))
    };
    let mut rest = headings.iter().peekable();
    for _ in 0..2 {
        let heading = rest.next_if(|heading| is_title(&page.words(**heading).to_lowercase()));
        let Some(heading) = heading else { break };
        page.remove(*heading);
    }
    let Some(heading) = rest.next().filter(|_| !description.is_empty()) else {
        return;
    };
    let text = page.words(*heading);
    let is_sentence = text.encode_utf16().count() >= 50 && text.ends_with(['.', '!', '?']);
    if is_sentence || text.to_lowercase() == words(description).to_lowercase() {
        let text = page.text(*heading);
        page.replace_with_text(*heading, "p", "article-lede", &text);
    }
}

fn article(source_url: &str, url: &str, html: &str, link: Option<&book::Link>) -> Answer {
    let page = Markup::parse(html);
    let host = Url::parse(url).ok();
    let host = host.as_ref().and_then(Url::host_str).unwrap_or_default();
    let about = json_ld::about(&page, url);
    let canonical = page.first(r#"link[rel="canonical"]"#);
    let canonical = canonical.and_then(|link| address(page.attribute(link, "href")?, url));

    let mut whole = Markup::parse(html);
    keep_summaries(&mut whole);
    if let (Some(link), Some(canonical)) = (whole.first(r#"link[rel="canonical"]"#), &canonical) {
        whole.set_attribute(link, "href", canonical);
    }
    let options = decruft::DecruftOptions {
        url: Some(url.to_string()),
        ..Default::default()
    };
    let read = decruft::parse(&whole.html(), &options);

    let first = |given: &[&str]| {
        let given = given.iter().map(|given| words(given));
        given
            .into_iter()
            .find(|given| !given.is_empty())
            .unwrap_or_default()
    };
    let text = |given: &Option<String>| given.clone().unwrap_or_default();
    let heading = || {
        let found = ["h1", "title"].map(|name| page.first(name).map(|node| page.words(node)));
        first(
            &found
                .map(Option::unwrap_or_default)
                .each_ref()
                .map(String::as_str),
        )
    };
    let title = first(&[
        &text(&read.title),
        &about.title,
        &text(&meta(&page, &["og:title", "twitter:title"])),
        &heading(),
    ]);
    if let Some(link) = link.filter(|_| book::is_challenge(&title)) {
        return Ok(from_link_alone(source_url, link));
    }
    let description = first(&[
        &text(&read.description),
        &about.description,
        &text(&meta(
            &page,
            &["description", "og:description", "twitter:description"],
        )),
    ]);
    let (byline, byline_date) = visible_byline(&page);
    let mut author = first(&[
        &byline,
        &about.author,
        &document_author(&page),
        &text(&read.author),
    ]);
    let dated = || {
        let names = [
            "article:published_time",
            "datePublished",
            "datepublished",
            "publishdate",
            "publish_date",
            "date",
        ];
        meta(&page, &names).or_else(|| {
            let time = page.first("time[datetime]")?;
            page.attribute(time, "datetime").map(String::from)
        })
    };
    let published = byline_date
        .or_else(|| dates::published(&text(&read.published)))
        .or_else(|| dates::published(&about.published))
        .or_else(|| dates::published(&dated()?));

    let own = link.is_none().then(|| book::link(url)).flatten();
    let book = book::from_page(&page, url, link.or(own.as_ref()));
    let mut shown = title.clone();
    // A shop page's byline is a reviewer's or another book's writer as often as this one's, and
    // Amazon's own title is a run of keywords.
    if let Some(book) = &book {
        author = book.author.clone().unwrap_or_default();
    }
    let named = book.as_ref().and_then(|book| book.title.clone());
    if let Some(named) = named.or_else(|| link.and_then(|link| link.title.clone())) {
        shown = named;
    }
    if shown.is_empty() {
        shown = host.to_string();
    }

    let readable = |html: &str| {
        let page = Markup::parse(html);
        page.body().is_some_and(|body| !page.words(body).is_empty())
    };
    let is_read = readable(&read.content);
    let content = if is_read {
        read.content
    } else {
        let root = content_root(&page);
        root.map_or_else(String::new, |root| page.inner_html(root))
    };
    let mut content = clean(&content, url);
    clean_headings(&mut content, &shown, &description);
    let body = content.body();
    let text = body.map_or_else(String::new, |body| content.words(body));
    // A page with no readable text still gives its card a title, a summary and pictures.
    let html = match body {
        Some(body) if !text.is_empty() => content.inner_html(body),
        _ => String::new(),
    };

    let lead = read.image.and_then(|image| address(&image, url));
    let mut pictures = picture_urls(&page, url);
    pictures.extend(about.pictures);
    pictures.extend(lead);
    let pictures = unique(pictures);
    let mut dimensions = dimensions(&page, url);
    dimensions.retain(|one| pictures.iter().any(|url| one["url"] == url.as_str()));
    let mut article = json!({
        "sourceUrl": source_url,
        "fetchedUrl": url,
        "canonicalUrl": canonical.as_deref().unwrap_or(url),
        "title": shown,
        "description": description,
        "author": author,
        "publishedDate": published,
        "html": html,
        "text": text,
        "imageUrls": pictures,
        "imageDimensions": dimensions,
        "safeEmbeds": embeds::collect(&page, url),
        "extractor": if is_read { "defuddle" } else { "fallback" },
    });
    if let Some(book) = book {
        article["book"] = book.book;
    }
    Ok(article)
}
