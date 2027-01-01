//! When two addresses are the same page.

use url::Url;

/// Query parameters that only say where a click came from, never which page it is.
const TRACKING: [&str; 14] = [
    "fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "mc_cid", "mc_eid", "igshid",
    "yclid", "twclid", "ttclid", "_ga", "_gl",
];

/// The key two captures of the same page share: scheme, host case, default port,
/// trailing slash, fragment, parameter order and tracking parameters do not tell
/// pages apart. `None` for anything that is not a web address.
#[must_use]
pub fn url_key(value: &str) -> Option<String> {
    let url = Url::parse(value.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let mut key = url.host_str()?.trim_end_matches('.').to_owned();
    if let Some(port) = url.port() {
        key.push(':');
        key.push_str(&port.to_string());
    }
    let path = url.path().trim_end_matches('/');
    key.push_str(path);
    let mut params: Vec<_> = url
        .query_pairs()
        .filter(|(name, _)| {
            let name = name.to_ascii_lowercase();
            !name.starts_with("utm_") && !TRACKING.contains(&name.as_str())
        })
        .collect();
    params.sort_by(|left, right| left.0.cmp(&right.0));
    if !params.is_empty() {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(params)
            .finish();
        key.push('?');
        key.push_str(&query);
    }
    Some(key)
}

#[cfg(test)]
mod tests {
    use super::url_key;

    #[test]
    fn one_page_has_one_key() {
        for same in [
            "http://example.com/a?b=1&c=2",
            "HTTPS://Example.com:443/a/?c=2&b=1#part",
            "https://example.com./a?utm_source=x&b=1&fbclid=y&c=2",
        ] {
            assert_eq!(
                url_key(same).as_deref(),
                Some("example.com/a?b=1&c=2"),
                "{same}"
            );
        }
        assert_eq!(
            url_key("https://example.com/").as_deref(),
            Some("example.com")
        );
    }

    #[test]
    fn different_pages_keep_different_keys() {
        let key = url_key("https://example.com/watch?v=1");
        for other in [
            "https://example.com/watch?v=2",
            "https://example.com/Watch?v=1",
            "https://example.com:8443/watch?v=1",
            "https://www.example.com/watch?v=1",
        ] {
            assert_ne!(url_key(other), key, "{other}");
        }
        assert_eq!(url_key("file:///tmp/a"), None);
        assert_eq!(url_key("not a link"), None);
    }
}
