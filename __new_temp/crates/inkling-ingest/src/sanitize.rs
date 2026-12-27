//! Untrusted HTML sanitizer and embed allowlist backed by `ammonia`.

use ammonia::{Builder, UrlRelative};
use std::collections::{HashMap, HashSet};
use url::Url;

const ALLOWED_EMBED_HOSTS: &[&str] = &[
    "youtube.com",
    "www.youtube.com",
    "youtube-nocookie.com",
    "www.youtube-nocookie.com",
    "player.vimeo.com",
    "open.spotify.com",
    "bandcamp.com",
];

/// Returns true only when `raw_url` is an HTTPS URL pointing at an allowlisted embed host.
pub fn is_allowed_embed_url(raw_url: &str) -> bool {
    let Ok(parsed) = Url::parse(raw_url.trim()) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    ALLOWED_EMBED_HOSTS.contains(&lower.as_str())
}

/// Sanitizes untrusted article HTML, stripping scripts, event handlers, styles,
/// and non-allowlisted embeds while resolving relative URLs against `base_url`.
pub fn sanitize_article_html(html: &str, base_url: Option<&Url>) -> String {
    let tags: HashSet<&str> = HashSet::from([
        "a",
        "abbr",
        "article",
        "aside",
        "b",
        "blockquote",
        "br",
        "caption",
        "cite",
        "code",
        "col",
        "colgroup",
        "dd",
        "del",
        "details",
        "dfn",
        "div",
        "dl",
        "dt",
        "em",
        "figcaption",
        "figure",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "hr",
        "i",
        "iframe",
        "img",
        "ins",
        "kbd",
        "li",
        "mark",
        "ol",
        "p",
        "pre",
        "q",
        "s",
        "samp",
        "section",
        "small",
        "span",
        "strong",
        "sub",
        "summary",
        "sup",
        "table",
        "tbody",
        "td",
        "tfoot",
        "th",
        "thead",
        "time",
        "tr",
        "u",
        "ul",
        "var",
        "wbr",
    ]);
    let mut attrs: HashMap<&str, HashSet<&str>> = HashMap::new();
    attrs.insert("a", HashSet::from(["href", "title"]));
    attrs.insert(
        "img",
        HashSet::from(["src", "alt", "title", "width", "height"]),
    );
    attrs.insert(
        "iframe",
        HashSet::from(["src", "title", "width", "height", "allowfullscreen"]),
    );
    attrs.insert("time", HashSet::from(["datetime"]));
    attrs.insert("code", HashSet::from(["class"]));
    attrs.insert("pre", HashSet::from(["class"]));
    attrs.insert("td", HashSet::from(["colspan", "rowspan"]));
    attrs.insert("th", HashSet::from(["colspan", "rowspan", "scope"]));

    let mut builder = Builder::empty();
    builder
        .tags(tags)
        .tag_attributes(attrs)
        .url_schemes(HashSet::from(["http", "https", "mailto"]))
        .link_rel(Some("noopener noreferrer"))
        .attribute_filter(|element, attribute, value| {
            if element == "iframe" && attribute == "src" && !is_allowed_embed_url(value) {
                return None;
            }
            Some(value.into())
        });

    if let Some(base) = base_url {
        builder.url_relative(UrlRelative::RewriteWithBase(base.clone()));
    } else {
        builder.url_relative(UrlRelative::Deny);
    }

    builder.clean(html).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_scripts_handlers_and_disallowed_iframes() {
        let base = Url::parse("https://example.com/posts/1").expect("url");
        let dirty = r#"
            <article>
                <h1 onclick="alert(1)">Hello</h1>
                <script>evil()</script>
                <a href="/about">About</a>
                <a href="javascript:alert(2)">Bad</a>
                <iframe src="https://evil.example/phish"></iframe>
                <iframe src="https://www.youtube-nocookie.com/embed/abc"></iframe>
            </article>
        "#;
        let clean = sanitize_article_html(dirty, Some(&base));
        assert!(!clean.contains("<script"));
        assert!(!clean.contains("onclick"));
        assert!(!clean.contains("javascript:"));
        assert!(!clean.contains("evil.example"));
        assert!(clean.contains("https://example.com/about"));
        assert!(clean.contains("https://www.youtube-nocookie.com/embed/abc"));
    }
}
