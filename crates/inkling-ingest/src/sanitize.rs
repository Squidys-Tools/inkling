//! Untrusted HTML sanitization delegating directly to `ammonia::Builder::default()`
//! with an additional HTTPS embed host filter for `<iframe>` elements.

use crate::providers::is_allowed_embed_url;
use ammonia::{Builder, UrlRelative};
use url::Url;

/// Sanitizes untrusted article HTML using `ammonia`'s maintained HTML5 safe defaults,
/// adding allowlisted HTTPS `<iframe>` embeds and rewriting relative links to `base_url`.
pub fn sanitize_article_html(html: &str, base_url: Option<&Url>) -> String {
    let mut builder = Builder::default();
    builder
        .add_tags(["iframe"])
        .add_tag_attributes(
            "iframe",
            ["src", "title", "width", "height", "allowfullscreen"],
        )
        .add_tag_attributes("code", ["class"])
        .add_tag_attributes("pre", ["class"])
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
