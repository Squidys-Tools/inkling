//! Text rules shared with `packages/ingestion` and `storage/shared.ts`. What they produce is
//! stored and compared, so each follows JavaScript where Rust's own idea of a space, a line
//! or a character differs.

use regex::{Captures, Regex};
use std::borrow::Cow;
use std::sync::LazyLock;
use url::{form_urlencoded, Url};

/// JavaScript's `\s`, for use inside a character class.
const SPACE: &str = r"\t\n\x0B\x0C\r \u{a0}\u{1680}\u{2000}-\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";
/// JavaScript's `.`, which stops at more than `\n`.
const DOT: &str = r"[^\n\r\u{2028}\u{2029}]";

macro_rules! pattern {
    ($name:ident, $source:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| {
            let source = $source.replace("SPACE", SPACE).replace("DOT", DOT);
            Regex::new(&source).expect("a valid pattern")
        });
    };
}

/// What JavaScript's `String.prototype.trim` takes off.
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

fn is_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

/// The text split where JavaScript's `\s+` matches, without empty words.
pub fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(is_space).filter(|word| !word.is_empty())
}

/// JSON with half a character, which JavaScript writes as one `\\ud83d` with no partner and Rust
/// has no text for, given the mark that JavaScript shows in its place.
fn mend(json: &[u8]) -> Vec<u8> {
    let unit = |at: usize| {
        let digits = json
            .get(at..at + 6)?
            .strip_prefix(b"\\u")
            .filter(|digits| digits.iter().all(u8::is_ascii_hexdigit))?;
        u16::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
    };
    let mut mended = Vec::with_capacity(json.len());
    let mut at = 0;
    while at < json.len() {
        let length = match (unit(at), unit(at + 6)) {
            (Some(0xd800..=0xdbff), Some(0xdc00..=0xdfff)) => 12,
            (Some(0xd800..=0xdfff), _) => {
                mended.extend_from_slice(b"\\ufffd");
                at += 6;
                continue;
            }
            // An escaped backslash does not start the next escape.
            _ if json[at] == b'\\' => 2,
            _ => 1,
        };
        let end = json.len().min(at + length);
        mended.extend_from_slice(&json[at..end]);
        at = end;
    }
    mended
}

/// Reads JSON as JavaScript would have, which allows half a character in a text.
pub fn read_json(json: &[u8]) -> serde_json::Result<serde_json::Value> {
    serde_json::from_slice(json).or_else(|error| {
        if json
            .windows(3)
            .any(|part| part.eq_ignore_ascii_case(b"\\ud"))
        {
            serde_json::from_slice(&mend(json))
        } else {
            Err(error)
        }
    })
}

/// The text trimmed, or `None` when nothing is left.
pub fn non_empty(text: Option<&str>) -> Option<&str> {
    text.map(trim).filter(|text| !text.is_empty())
}

/// `normalizeHttpUrl` in `storage/shared.ts`.
pub fn http_url(value: &str) -> Option<Url> {
    let mut url = Url::parse(trim(value)).ok()?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return None;
    }
    url.set_fragment(None);
    Some(url)
}

const TRACKING_PARAMS: [&str; 14] = [
    "fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "mc_cid", "mc_eid", "igshid",
    "yclid", "twclid", "ttclid", "_ga", "_gl",
];

/// `urlKey` in `packages/ingestion/src/url.ts`: what two captures of one page share.
pub fn url_key(url: &Url) -> String {
    let mut params: Vec<_> = url
        .query_pairs()
        .filter(|(name, _)| {
            let name = name.to_lowercase();
            !name.starts_with("utm_") && !TRACKING_PARAMS.contains(&name.as_str())
        })
        .collect();
    params.sort_by(|(left, _), (right, _)| left.encode_utf16().cmp(right.encode_utf16()));
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(params)
        .finish();
    let host = url.host_str().unwrap_or_default();
    let mut key = host.strip_suffix('.').unwrap_or(host).to_string();
    if let Some(port) = url.port() {
        key.push_str(&format!(":{port}"));
    }
    key.push_str(url.path().trim_end_matches('/'));
    if !query.is_empty() {
        key.push('?');
        key.push_str(&query);
    }
    key
}

pattern!(FENCE, r"(?s)```.*?```");
pattern!(FENCE_EDGES, r"^```[^\n]*\n?|\n?```$");
pattern!(CODE, r"`([^`]+)`");
pattern!(IMAGE, r"!\[([^\]]*)\]\([^)]*\)");
pattern!(LINK, r"\[([^\]]+)\]\([^)]*\)");
pattern!(STARS_3, r"\*\*\*(DOT*?)\*\*\*");
pattern!(STARS_2, r"\*\*(DOT*?)\*\*");
pattern!(STARS_1, r"\*(DOT*?)\*");
pattern!(STRUCK, r"~~(DOT*?)~~");
pattern!(HEADING, r"^[SPACE]{0,3}#{1,6}[SPACE]+");
pattern!(QUOTED, r"^[SPACE]*>[SPACE]?");
pattern!(
    BULLET,
    r"^[SPACE]*(?:[-+*]|[0-9]+[.)])[SPACE]+(?:\[[ xX]\][SPACE]+)?"
);
pattern!(COMMENT, r"(?s)^<!--.*?-->");
pattern!(AUTOLINK, r"^<([a-zA-Z][a-zA-Z0-9+.\-]{1,31}:[^<>SPACE]*)>");
pattern!(EMAIL, r"^<([^<>SPACE@]+@[^<>SPACE@]+)>");
pattern!(TAG_START, r"^(?:</?[a-zA-Z]|<![a-zA-Z]|<\?)");
pattern!(TAG_NAME, r"^[a-zA-Z][a-zA-Z0-9_\-]*");
pattern!(UNDERSCORES_3, r"___(DOT*?)___");
pattern!(UNDERSCORES_2, r"__(DOT*?)__");
pattern!(UNDERSCORES_1, r"_(DOT*?)_");
pattern!(WORD, r"^[\p{L}\p{N}_]$");
pattern!(ENTITY, r"&(?:#[xX]([0-9a-fA-F]+)|#([0-9]+)|[0-9A-Za-z]+);");
pattern!(SPACES, r"[SPACE]+");
pattern!(BEFORE_PUNCTUATION, r" ([.,;!?])");
pattern!(PLACEHOLDER, r"\x00([0-9]+)\x00");

/// Takes `pattern` off wherever a line starts, as JavaScript's `^` with the `m` flag has it.
fn strip_line_starts(text: &str, pattern: &Regex) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut copied = 0;
    let mut starts = true;
    for (at, c) in text.char_indices() {
        if starts && at >= copied {
            if let Some(found) = pattern.find(&text[at..]) {
                kept.push_str(&text[copied..at]);
                copied = at + found.end();
            }
        }
        starts = matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    }
    kept.push_str(&text[copied..]);
    kept
}

/// Tags that put words on either side of them, so taking one out leaves a space.
const BOUNDARY_TAGS: &[&str] = &[
    "br",
    "hr",
    "img",
    "input",
    "address",
    "article",
    "aside",
    "blockquote",
    "body",
    "caption",
    "dd",
    "details",
    "dialog",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hgroup",
    "html",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
];

fn strip_tags(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(opening) = rest.find('<') {
        kept.push_str(&rest[..opening]);
        rest = &rest[opening..];
        if let Some(comment) = COMMENT.find(rest) {
            rest = &rest[comment.end()..];
        } else if let Some(link) = AUTOLINK.captures(rest).or_else(|| EMAIL.captures(rest)) {
            kept.push_str(&link[1]);
            rest = &rest[link[0].len()..];
        } else if !TAG_START.is_match(rest) {
            kept.push('<');
            rest = &rest[1..];
        } else if let Some(closing) = rest.find('>') {
            let inside = trim(&rest[..closing])
                .trim_start_matches('<')
                .trim_start_matches('/');
            let name = TAG_NAME
                .find(inside)
                .map_or(String::new(), |name| name.as_str().to_lowercase());
            if BOUNDARY_TAGS.contains(&name.as_str()) {
                kept.push(' ');
            }
            rest = &rest[closing + 1..];
        } else {
            break;
        }
    }
    kept.push_str(rest);
    kept
}

/// Intraword `_` is literal, so emphasis touching a word stays as written.
fn strip_underscores(text: &str, pattern: &Regex) -> String {
    // JavaScript looks at one UTF-16 unit, so a letter that takes two is not one here.
    let word = |c: Option<char>| {
        c.is_some_and(|c| c.len_utf16() == 1 && WORD.is_match(c.encode_utf8(&mut [0; 4])))
    };
    pattern
        .replace_all(text, |found: &Captures| {
            let whole = found.get(0).expect("the whole match");
            let touches = word(text[..whole.start()].chars().next_back())
                || word(text[whole.end()..].chars().next());
            found[if touches { 0 } else { 1 }].to_string()
        })
        .into_owned()
}

/// HTML reads these control codes as the Windows characters they were usually meant as.
const WINDOWS_1252: [u32; 32] = [
    8364, 129, 8218, 402, 8222, 8230, 8224, 8225, 710, 8240, 352, 8249, 338, 141, 381, 143, 144,
    8216, 8217, 8220, 8221, 8226, 8211, 8212, 732, 8482, 353, 8250, 339, 157, 382, 376,
];

pub fn decode_entities(text: &str) -> Cow<'_, str> {
    ENTITY.replace_all(text, |found: &Captures| {
        let code = match (found.get(1), found.get(2)) {
            (Some(hex), _) => u32::from_str_radix(hex.as_str(), 16),
            (_, Some(decimal)) => decimal.as_str().parse(),
            _ => return html_escape::decode_html_entities(&found[0]).into_owned(),
        };
        let code = match code {
            Ok(0) | Err(_) => 0xfffd,
            Ok(code @ 128..=159) => WINDOWS_1252[code as usize - 128],
            Ok(code) => code,
        };
        char::from_u32(code).unwrap_or('\u{fffd}').to_string()
    })
}

/// `markdownToPlainText` in `packages/ingestion/src/markdown-text.ts`, in the same order: each
/// step reads what the one before it left.
pub fn markdown_to_plain_text(markdown: &str) -> String {
    let mut code: Vec<String> = Vec::new();
    let mut protect = |text: String| {
        code.push(text);
        format!("\0{}\0", code.len() - 1)
    };
    let mut text = FENCE
        .replace_all(markdown, |block: &Captures| {
            protect(FENCE_EDGES.replace_all(&block[0], "").into_owned())
        })
        .into_owned();
    text = CODE
        .replace_all(&text, |found: &Captures| protect(found[1].to_string()))
        .into_owned();
    for pattern in [&IMAGE, &LINK, &STARS_3, &STARS_2, &STARS_1, &STRUCK] {
        text = pattern.replace_all(&text, "$1").into_owned();
    }
    for pattern in [&HEADING, &QUOTED, &BULLET] {
        text = strip_line_starts(&text, pattern);
    }
    text = strip_tags(&text);
    for pattern in [&UNDERSCORES_3, &UNDERSCORES_2, &UNDERSCORES_1] {
        text = strip_underscores(&text, pattern);
    }
    text = decode_entities(&text).into_owned();
    text = SPACES.replace_all(&text, " ").into_owned();
    text = BEFORE_PUNCTUATION
        .replace_all(trim(&text), "$1")
        .into_owned();
    PLACEHOLDER
        .replace_all(&text, |found: &Captures| {
            let index = found[1].parse::<usize>().ok();
            index
                .and_then(|index| code.get(index))
                .cloned()
                .unwrap_or_default()
        })
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_character_reads_as_the_mark_javascript_shows() {
        let read = |json: &str| read_json(json.as_bytes()).unwrap();
        assert_eq!(
            read(
                r#"["a\ud83d", "\uDE00b", "\ud83d\ude00", "\\ud83d", "\ud83d\ud83d\ude00", "\u0041"]"#
            ),
            serde_json::json!([
                "a\u{fffd}",
                "\u{fffd}b",
                "\u{1f600}",
                "\\ud83d",
                "\u{fffd}\u{1f600}",
                "A"
            ])
        );
        assert!(read_json(br#"{"a": "\ud83d""#).is_err());
        assert!(read_json(br#"["\ud83"]"#).is_err());
    }
}
