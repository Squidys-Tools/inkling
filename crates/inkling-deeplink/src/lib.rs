//! Parser and validator for `inkling://` desktop deep links (`save`, `note`, `quote`, `open`, `pair`).

use inkling_core::parse_safe_http_url;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use thiserror::Error;
use url::Url;

pub const DEEPLINK_SCHEME: &str = "inkling";
pub const MAX_TEXT_LEN: usize = 64 * 1024;
/// Maximum accepted raw length of a single `inkling://` deep link URL (8 KiB).
pub const MAX_DEEPLINK_URL_LEN: usize = 8 * 1024;
/// Maximum number of query parameters permitted in a deep link URL.
pub const MAX_DEEPLINK_PARAMS: usize = 32;

const FORBIDDEN_TARGET_SCHEMES: &[&str] = &["javascript", "data", "vbscript", "file"];

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DeepLinkError {
    #[error("deep link url length {len} exceeds maximum of {limit} bytes")]
    UrlTooLong { len: usize, limit: usize },
    #[error("deep link contains {count} parameters, exceeding limit of {limit}")]
    TooManyParams { count: usize, limit: usize },
    #[error("deep link contains forbidden control characters")]
    ControlCharacters,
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
const fn classify_route(host: &str) -> Option<DeepLinkRoute> {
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

#[must_use]
fn contains_disallowed_control_char(input: &str) -> bool {
    input
        .bytes()
        .any(|b| b == 0 || (b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r')) || b == 0x7F)
}

#[must_use]
fn has_forbidden_target_scheme(raw: &str) -> bool {
    let mut buf = [0u8; 16];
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
        if len >= buf.len() {
            return false;
        }
        buf[len] = byte.to_ascii_lowercase();
        len += 1;
    }
    found_colon
        && FORBIDDEN_TARGET_SCHEMES
            .iter()
            .any(|scheme| &buf[..len] == scheme.as_bytes())
}

#[derive(Default)]
struct ParsedParams {
    url: Option<String>,
    title: Option<String>,
    selection: Option<String>,
    image: Option<String>,
    alt: Option<String>,
    body: Option<String>,
    text: Option<String>,
    attribution: Option<String>,
    author: Option<String>,
    id: Option<String>,
    q: Option<String>,
    query: Option<String>,
    last_key_is_url: bool,
}

fn record_param_slot(slot: &mut Option<String>, raw_value: &str) {
    if slot.is_some() {
        return;
    }
    let decoded = decode_plus_param(raw_value);
    let trimmed = truncate_str(decoded.trim(), MAX_TEXT_LEN).trim();
    if !trimmed.is_empty() {
        *slot = Some(trimmed.to_owned());
    }
}

fn collect_and_validate_params(parsed: &Url) -> Result<ParsedParams, DeepLinkError> {
    let mut params = ParsedParams::default();
    let mut param_count = 0usize;
    for (k, v) in parsed.query_pairs() {
        param_count += 1;
        if param_count > MAX_DEEPLINK_PARAMS {
            return Err(DeepLinkError::TooManyParams {
                count: param_count,
                limit: MAX_DEEPLINK_PARAMS,
            });
        }
        if contains_disallowed_control_char(&k) || contains_disallowed_control_char(&v) {
            return Err(DeepLinkError::ControlCharacters);
        }
        let key = k.as_ref();
        params.last_key_is_url = key == "url";
        match key {
            "url" => record_param_slot(&mut params.url, &v),
            "title" => record_param_slot(&mut params.title, &v),
            "selection" => record_param_slot(&mut params.selection, &v),
            "image" => record_param_slot(&mut params.image, &v),
            "alt" => record_param_slot(&mut params.alt, &v),
            "body" => record_param_slot(&mut params.body, &v),
            "text" => record_param_slot(&mut params.text, &v),
            "attribution" => record_param_slot(&mut params.attribution, &v),
            "author" => record_param_slot(&mut params.author, &v),
            "id" => record_param_slot(&mut params.id, &v),
            "q" => record_param_slot(&mut params.q, &v),
            "query" => record_param_slot(&mut params.query, &v),
            _ => {}
        }
    }
    Ok(params)
}

pub fn parse_deeplink(raw: &str) -> Result<DeepLinkIntent, DeepLinkError> {
    let trimmed_raw = raw.trim();
    if trimmed_raw.len() > MAX_DEEPLINK_URL_LEN {
        return Err(DeepLinkError::UrlTooLong {
            len: trimmed_raw.len(),
            limit: MAX_DEEPLINK_URL_LEN,
        });
    }
    if trimmed_raw.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return Err(DeepLinkError::ControlCharacters);
    }

    let parsed = Url::parse(trimmed_raw).map_err(|e| DeepLinkError::InvalidUrl(e.to_string()))?;
    if !parsed.scheme().eq_ignore_ascii_case(DEEPLINK_SCHEME) {
        return Err(DeepLinkError::WrongScheme(parsed.scheme().to_owned()));
    }

    let host = parsed.host_str().unwrap_or_default();
    let Some(route) = classify_route(host) else {
        return Err(DeepLinkError::UnknownAction(host.to_ascii_lowercase()));
    };

    let mut params = collect_and_validate_params(&parsed)?;

    match route {
        DeepLinkRoute::Save => {
            let raw_url = params
                .url
                .take()
                .ok_or(DeepLinkError::MissingParam("url"))?;
            let url = resolve_target_url(&parsed, &raw_url, params.last_key_is_url)?;
            // The extension's link carries a selection for a quote, and an address for an image.
            if let Some(body) = params.selection.take() {
                Ok(DeepLinkIntent::SaveQuote {
                    body,
                    attribution: params.title.take(),
                    source_url: Some(url),
                })
            } else if let Some(image) = params.image.take() {
                Ok(DeepLinkIntent::SaveUrl {
                    url: resolve_target_url(&parsed, &image, params.last_key_is_url)?,
                    title: params.alt.take(),
                })
            } else {
                Ok(DeepLinkIntent::SaveUrl {
                    url,
                    title: params.title.take(),
                })
            }
        }
        DeepLinkRoute::Note => {
            let body = params
                .body
                .take()
                .or_else(|| params.text.take())
                .filter(|b| !b.trim().is_empty())
                .ok_or(DeepLinkError::MissingParam("body"))?;
            Ok(DeepLinkIntent::SaveNote {
                title: params.title.take(),
                body,
            })
        }
        DeepLinkRoute::Quote => {
            let body = params
                .body
                .take()
                .or_else(|| params.text.take())
                .filter(|b| !b.trim().is_empty())
                .ok_or(DeepLinkError::MissingParam("body"))?;
            let source_url = match params.url.take() {
                Some(raw_url) => Some(resolve_target_url(
                    &parsed,
                    &raw_url,
                    params.last_key_is_url,
                )?),
                None => None,
            };
            Ok(DeepLinkIntent::SaveQuote {
                body,
                attribution: params.attribution.take().or_else(|| params.author.take()),
                source_url,
            })
        }
        DeepLinkRoute::Item => {
            let item_id = params
                .id
                .take()
                .or_else(|| first_path_segment(&parsed))
                .ok_or(DeepLinkError::MissingParam("id"))?;
            Ok(DeepLinkIntent::OpenItem { item_id })
        }
        DeepLinkRoute::Space => {
            let space_id = params
                .id
                .take()
                .or_else(|| first_path_segment(&parsed))
                .ok_or(DeepLinkError::MissingParam("id"))?;
            Ok(DeepLinkIntent::OpenSpace { space_id })
        }
        DeepLinkRoute::Search => Ok(DeepLinkIntent::FocusSearch {
            query: params.q.take().or_else(|| params.query.take()),
        }),
    }
}

fn resolve_target_url(
    parsed: &Url,
    raw_url: &str,
    last_key_is_url: bool,
) -> Result<String, DeepLinkError> {
    if raw_url.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return Err(DeepLinkError::ControlCharacters);
    }
    if has_forbidden_target_scheme(raw_url) {
        return Err(DeepLinkError::UnsafeTargetUrl(
            "forbidden target url scheme".to_owned(),
        ));
    }
    let mut safe =
        parse_safe_http_url(raw_url).map_err(|e| DeepLinkError::UnsafeTargetUrl(e.to_string()))?;
    if safe.fragment().is_none()
        && last_key_is_url
        && let Some(frag) = parsed.fragment().filter(|f| !f.is_empty())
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

    #[test]
    fn enforces_url_length_param_count_control_chars_and_javascript_target_rejection() {
        let too_long = format!(
            "inkling://note?body={}",
            "a".repeat(MAX_DEEPLINK_URL_LEN + 1)
        );
        assert!(matches!(
            parse_deeplink(&too_long),
            Err(DeepLinkError::UrlTooLong { .. })
        ));

        let mut many_params = String::from("inkling://search?");
        for i in 0..=MAX_DEEPLINK_PARAMS {
            if i > 0 {
                many_params.push('&');
            }
            let _ = std::fmt::Write::write_fmt(&mut many_params, format_args!("p{i}=1"));
        }
        assert!(matches!(
            parse_deeplink(&many_params),
            Err(DeepLinkError::TooManyParams { .. })
        ));

        assert_eq!(
            parse_deeplink("inkling://note?body=hello\r\nworld"),
            Err(DeepLinkError::ControlCharacters)
        );
        assert_eq!(
            parse_deeplink("inkling://note?body=hello%00world"),
            Err(DeepLinkError::ControlCharacters)
        );

        for bad_target in [
            "inkling://save?url=javascript%3Aalert(1)",
            "inkling://save?url=JaVaScRiPt%3Aalert(1)",
            "inkling://save?url=data%3Atext%2Fhtml%2C%3Cscript%3E",
            "inkling://save?url=vbscript%3Amsgbox(1)",
            "inkling://save?url=file%3A%2F%2F%2Fetc%2Fpasswd",
        ] {
            assert!(
                matches!(
                    parse_deeplink(bad_target),
                    Err(DeepLinkError::UnsafeTargetUrl(_))
                ),
                "target={bad_target}"
            );
        }
    }

    #[test]
    fn the_extensions_capture_link_keeps_its_quote_or_image() {
        let quote = parse_deeplink(
            "inkling://capture?url=https%3A%2F%2Fexample.com%2Fa&title=Example&selection=Stay+curious&via=extension",
        );
        assert_eq!(
            quote,
            Ok(DeepLinkIntent::SaveQuote {
                body: "Stay curious".to_owned(),
                attribution: Some("Example".to_owned()),
                source_url: Some("https://example.com/a".to_owned()),
            })
        );
        let image = parse_deeplink(
            "inkling://capture?url=https%3A%2F%2Fexample.com%2Fa&image=https%3A%2F%2Fexample.com%2Fb.png&alt=Loaf&via=extension",
        );
        assert_eq!(
            image,
            Ok(DeepLinkIntent::SaveUrl {
                url: "https://example.com/b.png".to_owned(),
                title: Some("Loaf".to_owned()),
            })
        );
        assert!(
            parse_deeplink(
                "inkling://capture?url=https%3A%2F%2Fexample.com&image=file%3A%2F%2F%2Fetc%2Fpasswd"
            )
            .is_err()
        );
    }
}
