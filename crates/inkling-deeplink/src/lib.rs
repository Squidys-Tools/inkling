//! Parser and validator for `inkling://` desktop deep links (`save`, `note`, `quote`, `open`, `pair`).

use inkling_core::parse_safe_http_url;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use thiserror::Error;
use url::Url;

pub const DEEPLINK_SCHEME: &str = "inkling";
pub const MAX_TEXT_LEN: usize = 64 * 1024;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DeepLinkError {
    #[error("invalid deep link url: {0}")]
    InvalidUrl(String),
    #[error("unsupported scheme `{0}`; expected `inkling`")]
    WrongScheme(String),
    #[error("unknown deep link action `{0}`")]
    UnknownAction(String),
    #[error("missing required parameter `{0}`")]
    MissingParam(&'static str),
    #[error("unsafe target url: {0}")]
    UnsafeTargetUrl(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "kebab-case")]
pub enum DeepLinkIntent {
    SaveUrl {
        url: String,
        title: Option<String>,
    },
    SaveNote {
        title: Option<String>,
        body: String,
    },
    SaveQuote {
        body: String,
        attribution: Option<String>,
        source_url: Option<String>,
    },
    OpenItem {
        item_id: String,
    },
    OpenSpace {
        space_id: String,
    },
    FocusSearch {
        query: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeepLinkRoute {
    Save,
    Note,
    Quote,
    Item,
    Space,
    Search,
}

#[must_use]
fn classify_route(host: &str) -> Option<DeepLinkRoute> {
    if host.eq_ignore_ascii_case("save") || host.eq_ignore_ascii_case("capture") {
        Some(DeepLinkRoute::Save)
    } else if host.eq_ignore_ascii_case("note") {
        Some(DeepLinkRoute::Note)
    } else if host.eq_ignore_ascii_case("quote") {
        Some(DeepLinkRoute::Quote)
    } else if host.eq_ignore_ascii_case("item") || host.eq_ignore_ascii_case("open") {
        Some(DeepLinkRoute::Item)
    } else if host.eq_ignore_ascii_case("space") {
        Some(DeepLinkRoute::Space)
    } else if host.eq_ignore_ascii_case("search") {
        Some(DeepLinkRoute::Search)
    } else {
        None
    }
}

/// Parses and validates an `inkling://` deep link into a typed [`DeepLinkIntent`].
///
/// # Errors
/// Returns [`DeepLinkError`] for non-`inkling://` URLs, missing required fields, or unsafe HTTP URLs.
pub fn parse_deeplink(raw: &str) -> Result<DeepLinkIntent, DeepLinkError> {
    let parsed = Url::parse(raw.trim()).map_err(|e| DeepLinkError::InvalidUrl(e.to_string()))?;
    if !parsed.scheme().eq_ignore_ascii_case(DEEPLINK_SCHEME) {
        return Err(DeepLinkError::WrongScheme(parsed.scheme().to_owned()));
    }

    let host = parsed.host_str().unwrap_or_default();
    let Some(route) = classify_route(host) else {
        return Err(DeepLinkError::UnknownAction(host.to_ascii_lowercase()));
    };

    let param = |key: &str| -> Option<String> {
        parsed
            .query_pairs()
            .filter(|(k, _)| k == key)
            .find_map(|(_, v)| {
                let decoded = decode_plus_param(&v);
                let trimmed = truncate_str(decoded.trim(), MAX_TEXT_LEN).trim();
                (!trimmed.is_empty()).then(|| trimmed.to_owned())
            })
    };

    match route {
        DeepLinkRoute::Save => {
            let raw_url = param("url").ok_or(DeepLinkError::MissingParam("url"))?;
            Ok(DeepLinkIntent::SaveUrl {
                url: resolve_target_url(&parsed, &raw_url)?,
                title: param("title"),
            })
        }
        DeepLinkRoute::Note => {
            let body = param("body")
                .or_else(|| param("text"))
                .filter(|b| !b.trim().is_empty())
                .ok_or(DeepLinkError::MissingParam("body"))?;
            Ok(DeepLinkIntent::SaveNote {
                title: param("title"),
                body,
            })
        }
        DeepLinkRoute::Quote => {
            let body = param("body")
                .or_else(|| param("text"))
                .filter(|b| !b.trim().is_empty())
                .ok_or(DeepLinkError::MissingParam("body"))?;
            let source_url = match param("url") {
                Some(raw_url) => Some(resolve_target_url(&parsed, &raw_url)?),
                None => None,
            };
            Ok(DeepLinkIntent::SaveQuote {
                body,
                attribution: param("attribution").or_else(|| param("author")),
                source_url,
            })
        }
        DeepLinkRoute::Item => {
            let item_id = param("id")
                .or_else(|| first_path_segment(&parsed))
                .ok_or(DeepLinkError::MissingParam("id"))?;
            Ok(DeepLinkIntent::OpenItem { item_id })
        }
        DeepLinkRoute::Space => {
            let space_id = param("id")
                .or_else(|| first_path_segment(&parsed))
                .ok_or(DeepLinkError::MissingParam("id"))?;
            Ok(DeepLinkIntent::OpenSpace { space_id })
        }
        DeepLinkRoute::Search => Ok(DeepLinkIntent::FocusSearch {
            query: param("q").or_else(|| param("query")),
        }),
    }
}

fn resolve_target_url(parsed: &Url, raw_url: &str) -> Result<String, DeepLinkError> {
    let mut safe =
        parse_safe_http_url(raw_url).map_err(|e| DeepLinkError::UnsafeTargetUrl(e.to_string()))?;
    if safe.fragment().is_none()
        && let Some(frag) = parsed.fragment().filter(|f| !f.is_empty())
        && parsed.query_pairs().last().is_some_and(|(k, _)| k == "url")
    {
        safe.set_fragment(Some(frag));
    }
    Ok(safe.into())
}

#[must_use]
fn decode_plus_param(raw: &str) -> Cow<'_, str> {
    // `url::Url::query_pairs()` decodes `+` to space per application/x-www-form-urlencoded;
    // normalize non-breaking/invisible whitespace so whitespace-only payloads are rejected cleanly.
    if !raw.contains('\u{200B}') {
        return Cow::Borrowed(raw);
    }
    Cow::Owned(raw.replace('\u{200B}', ""))
}

fn first_path_segment(url: &Url) -> Option<String> {
    url.path_segments()?
        .find(|s| !s.is_empty())
        .filter(|s| {
            s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        .map(str::to_owned)
}

#[must_use]
fn truncate_str(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_save_url_note_quote_and_open_intents() {
        let save = parse_deeplink("inkling://save?url=https%3A%2F%2Frust-lang.org&title=Rust")
            .expect("save");
        assert_eq!(
            save,
            DeepLinkIntent::SaveUrl {
                url: "https://rust-lang.org/".to_owned(),
                title: Some("Rust".to_owned()),
            }
        );

        let open = parse_deeplink("inkling://item/item_123").expect("open");
        assert_eq!(
            open,
            DeepLinkIntent::OpenItem {
                item_id: "item_123".to_owned()
            }
        );

        let quote =
            parse_deeplink("inkling://quote?text=Simplicity&author=Dijkstra").expect("quote");
        assert_eq!(
            quote,
            DeepLinkIntent::SaveQuote {
                body: "Simplicity".to_owned(),
                attribution: Some("Dijkstra".to_owned()),
                source_url: None,
            }
        );
    }

    #[test]
    fn matches_mixed_case_scheme_and_routes_without_allocating() {
        let captured =
            parse_deeplink("INKLING://Capture?url=https%3A%2F%2Fexample.com").expect("capture");
        assert_eq!(
            captured,
            DeepLinkIntent::SaveUrl {
                url: "https://example.com/".to_owned(),
                title: None,
            }
        );

        let space = parse_deeplink("inkling://SPACE/space_42").expect("space");
        assert_eq!(
            space,
            DeepLinkIntent::OpenSpace {
                space_id: "space_42".to_owned()
            }
        );

        assert_eq!(
            parse_deeplink("inkling://UnKnown?id=1"),
            Err(DeepLinkError::UnknownAction("unknown".to_owned()))
        );
    }

    #[test]
    fn borrows_clean_params_and_truncates_utf8_boundaries_without_extra_copies() {
        assert!(matches!(
            decode_plus_param("plain value"),
            Cow::Borrowed("plain value")
        ));
        let stripped = decode_plus_param("a\u{200B}b");
        assert!(matches!(stripped, Cow::Owned(_)));
        assert_eq!(stripped.as_ref(), "ab");

        assert_eq!(truncate_str("café", 4), "caf");
        assert_eq!(truncate_str("café", 5), "café");
    }

    #[test]
    fn decodes_plus_encoded_params_and_rejects_whitespace_only_notes_and_quotes() {
        let note = parse_deeplink("inkling://note?title=My+Rust+Note&body=Hello+from+deep+link")
            .expect("plus note");
        assert_eq!(
            note,
            DeepLinkIntent::SaveNote {
                title: Some("My Rust Note".to_owned()),
                body: "Hello from deep link".to_owned(),
            }
        );

        let quote = parse_deeplink("inkling://quote?body=Less+is+more&author=Mies+van+der+Rohe")
            .expect("plus quote");
        assert_eq!(
            quote,
            DeepLinkIntent::SaveQuote {
                body: "Less is more".to_owned(),
                attribution: Some("Mies van der Rohe".to_owned()),
                source_url: None,
            }
        );

        let search = parse_deeplink("inkling://search?q=cobalt+porcelain").expect("search");
        assert_eq!(
            search,
            DeepLinkIntent::FocusSearch {
                query: Some("cobalt porcelain".to_owned()),
            }
        );

        for invalid in [
            "inkling://note?body=+++",
            "inkling://note?body=%20%09%0A",
            "inkling://note?text=%E2%80%8B%20",
            "inkling://quote?body=+++",
            "inkling://quote?text=%20%20%09",
        ] {
            assert_eq!(
                parse_deeplink(invalid),
                Err(DeepLinkError::MissingParam("body")),
                "url={invalid}"
            );
        }
    }

    #[test]
    fn preserves_encoded_fragments_raw_trailing_fragments_and_quotes_safely() {
        let encoded = parse_deeplink(
            "inkling://save?url=https%3A%2F%2Fexample.com%2Fdocs%23section-2&title=%22Quoted+Title%22",
        )
        .expect("encoded fragment save");
        assert_eq!(
            encoded,
            DeepLinkIntent::SaveUrl {
                url: "https://example.com/docs#section-2".to_owned(),
                title: Some("\"Quoted Title\"".to_owned()),
            }
        );

        let trailing = parse_deeplink("inkling://save?url=https://example.com/docs#intro")
            .expect("trailing fragment save");
        assert_eq!(
            trailing,
            DeepLinkIntent::SaveUrl {
                url: "https://example.com/docs#intro".to_owned(),
                title: None,
            }
        );

        let quote = parse_deeplink(
            "inkling://quote?body=%22Stay+curious%2C%22+she+said.&author=O%27Connor&url=https%3A%2F%2Fexample.com%2Fessay%23fn-1",
        )
        .expect("quoted fragment");
        assert_eq!(
            quote,
            DeepLinkIntent::SaveQuote {
                body: "\"Stay curious,\" she said.".to_owned(),
                attribution: Some("O'Connor".to_owned()),
                source_url: Some("https://example.com/essay#fn-1".to_owned()),
            }
        );
    }

    #[test]
    fn blocks_ssrf_urls_and_wrong_schemes() {
        assert!(matches!(
            parse_deeplink("inkling://save?url=http%3A%2F%2F127.0.0.1%3A8080"),
            Err(DeepLinkError::UnsafeTargetUrl(_))
        ));
        assert!(matches!(
            parse_deeplink("https://getinkling.dev"),
            Err(DeepLinkError::WrongScheme(_))
        ));
    }
}
