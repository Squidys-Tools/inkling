//! Untrusted HTML sanitization delegating directly to `ammonia::Builder::default()`
//! with an additional HTTPS embed host filter for `<iframe>` elements.

use crate::providers::is_allowed_embed_url;
use ammonia::{Builder, UrlRelative};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::LazyLock;
use url::Url;

const FORBIDDEN_URI_SCHEMES: &[&str] = &["javascript", "data", "vbscript", "file"];
const URL_ATTRIBUTES: &[&str] = &["href", "src", "cite", "action", "poster"];

/// Returns `true` when `raw` begins with a dangerous URI scheme (`javascript:`, `data:`,
/// `vbscript:`, or `file:`), even if obfuscated with mixed case, leading whitespace,
/// or embedded ASCII control characters.
#[must_use]
pub fn has_forbidden_uri_scheme(raw: &str) -> bool {
    let mut scheme_buf = [0u8; 16];
    let mut len = 0usize;
    let mut found_colon = false;

    for &byte in raw.as_bytes() {
        if byte <= b' ' || byte == 0x7F {
            continue;
        }
        if byte == b':' {
            found_colon = true;
            break;
        }
        if len >= scheme_buf.len() {
            return false;
        }
        scheme_buf[len] = byte.to_ascii_lowercase();
        len += 1;
    }

    if !found_colon || len == 0 {
        return false;
    }
    let scheme = &scheme_buf[..len];
    FORBIDDEN_URI_SCHEMES
        .iter()
        .any(|forbidden| scheme == forbidden.as_bytes())
}

thread_local! {
    static ACTIVE_BASE_URL: RefCell<Option<Url>> = const { RefCell::new(None) };
}

struct BaseUrlGuard {
    previous: Option<Url>,
}

impl BaseUrlGuard {
    fn set(base: &Url) -> Self {
        let previous = ACTIVE_BASE_URL.with(|cell| cell.borrow_mut().replace(base.clone()));
        Self { previous }
    }
}

impl Drop for BaseUrlGuard {
    fn drop(&mut self) {
        let previous = self.previous.take();
        ACTIVE_BASE_URL.with(|cell| {
            *cell.borrow_mut() = previous;
        });
    }
}

fn configure_base_builder() -> Builder<'static> {
    let mut builder = Builder::default();
    builder
        .url_schemes(HashSet::from(["http", "https", "mailto"]))
        .add_tags(["iframe"])
        .add_tag_attributes(
            "iframe",
            ["src", "title", "width", "height", "allowfullscreen"],
        )
        .add_tag_attributes("code", ["class"])
        .add_tag_attributes("pre", ["class"])
        .link_rel(Some("noopener noreferrer"))
        .attribute_filter(|element, attribute, value| {
            if URL_ATTRIBUTES.contains(&attribute)
                && (has_forbidden_uri_scheme(value) || value.bytes().any(|b| b < 0x20 || b == 0x7F))
            {
                return None;
            }
            if element == "iframe" && attribute == "src" && !is_allowed_embed_url(value) {
                return None;
            }
            Some(value.into())
        });
    builder
}

fn rewrite_with_active_base(relative: &str) -> Option<Cow<'_, str>> {
    if has_forbidden_uri_scheme(relative) || relative.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return None;
    }
    ACTIVE_BASE_URL.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|base| base.join(relative).ok())
            .filter(|resolved| matches!(resolved.scheme(), "http" | "https"))
            .map(|resolved| Cow::Owned(resolved.into()))
    })
}

static DENY_RELATIVE_SANITIZER: LazyLock<Builder<'static>> = LazyLock::new(|| {
    let mut builder = configure_base_builder();
    builder.url_relative(UrlRelative::Deny);
    builder
});

static REWRITE_RELATIVE_SANITIZER: LazyLock<Builder<'static>> = LazyLock::new(|| {
    let mut builder = configure_base_builder();
    builder.url_relative(UrlRelative::Custom(Box::new(rewrite_with_active_base)));
    builder
});

/// Sanitizes untrusted article HTML using `ammonia`'s maintained HTML5 safe defaults,
/// adding allowlisted HTTPS `<iframe>` embeds and rewriting relative links to `base_url`.
#[must_use]
pub fn sanitize_article_html(html: &str, base_url: Option<&Url>) -> String {
    if html.len() > crate::extract::MAX_HTML_BYTES {
        return String::new();
    }
    base_url.map_or_else(
        || DENY_RELATIVE_SANITIZER.clean(html).to_string(),
        |base| {
            let _guard = BaseUrlGuard::set(base);
            REWRITE_RELATIVE_SANITIZER.clean(html).to_string()
        },
    )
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

    #[test]
    fn reuses_cached_sanitizer_across_distinct_base_urls_and_none() {
        let base_a = Url::parse("https://alpha.example/docs/intro").expect("url");
        let base_b = Url::parse("https://beta.example/blog/post").expect("url");
        let fragment = r#"<a href="/guide">Guide</a><a href="next">Next</a>"#;

        let clean_a = sanitize_article_html(fragment, Some(&base_a));
        assert!(clean_a.contains("https://alpha.example/guide"));
        assert!(clean_a.contains("https://alpha.example/docs/next"));

        let clean_b = sanitize_article_html(fragment, Some(&base_b));
        assert!(clean_b.contains("https://beta.example/guide"));
        assert!(clean_b.contains("https://beta.example/blog/next"));
        assert!(!clean_b.contains("alpha.example"));

        let clean_none = sanitize_article_html(fragment, None);
        assert!(!clean_none.contains("href="));
    }

    #[test]
    fn strips_javascript_data_vbscript_and_file_uris_including_obfuscated_variants() {
        let base = Url::parse("https://example.com/posts/1").expect("url");
        let dirty = concat!(
            r#"<a href="javascript:alert(1)">js</a>"#,
            r#"<a href="  JaVa&#9;ScRiPt:alert(2)">obf</a>"#,
            r#"<a href="vbscript:msgbox(1)">vbs</a>"#,
            r#"<a href="data:text/html,<script>alert(3)</script>">data</a>"#,
            r#"<a href="file:///etc/passwd">file</a>"#,
            r#"<img src="data:image/svg+xml,<svg onload=alert(4)>" />"#,
            r#"<a href="https://example.com/safe">safe</a>"#,
        );
        let clean = sanitize_article_html(dirty, Some(&base));
        assert!(!clean.to_ascii_lowercase().contains("javascript:"));
        assert!(!clean.to_ascii_lowercase().contains("vbscript:"));
        assert!(!clean.to_ascii_lowercase().contains("data:"));
        assert!(!clean.to_ascii_lowercase().contains("file:"));
        assert!(clean.contains("https://example.com/safe"));

        assert!(has_forbidden_uri_scheme("javascript:alert(1)"));
        assert!(has_forbidden_uri_scheme("  JaVa	ScRiPt:alert(1)"));
        assert!(has_forbidden_uri_scheme(
            "vb
script:msgbox(1)"
        ));
        assert!(has_forbidden_uri_scheme("DATA:text/html,hi"));
        assert!(has_forbidden_uri_scheme("FILE:///etc/hosts"));
        assert!(!has_forbidden_uri_scheme(
            "https://example.com/javascript:ok"
        ));
    }
}
