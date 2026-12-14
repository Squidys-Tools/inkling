use serde_json::{Map, Value};
use std::error::Error;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use url::Url;

const MAX_URL_BYTES: usize = 8_192;
const MAX_DEFUDDLED_HTML_BYTES: usize = 2 * 1024 * 1024;
const MAX_AUTHOR_BYTES: usize = 240;
const MAX_PUBLISHED_DATE_BYTES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureValidationError {
    message: String,
}

impl CaptureValidationError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for CaptureValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for CaptureValidationError {}

type ValidationResult<T> = Result<T, CaptureValidationError>;

fn invalid<T>(message: impl Into<String>) -> ValidationResult<T> {
    Err(CaptureValidationError::new(message))
}

fn optional_string(object: &Map<String, Value>, key: &str) -> ValidationResult<Option<String>> {
    match object.get(key) {
        None => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => invalid(format!("{key} must be a string")),
    }
}

fn optional_nullable_string(
    object: &Map<String, Value>,
    key: &str,
) -> ValidationResult<Option<Option<String>>> {
    match object.get(key) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(Value::String(value)) => Ok(Some(Some(value.clone()))),
        Some(_) => invalid(format!("{key} must be a string or null")),
    }
}

fn check_length(value: Option<&str>, max: usize, field: &str) -> ValidationResult<()> {
    if let Some(value) = value {
        if value.trim().len() > max {
            return invalid(format!("{field} must be at most {max} characters"));
        }
    }
    Ok(())
}

fn validate_capture_url(input: &str) -> ValidationResult<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_URL_BYTES {
        return invalid("url must be 1-8192 characters");
    }
    let parsed =
        Url::parse(trimmed).map_err(|_| CaptureValidationError::new("url could not be parsed"))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return invalid("only HTTP and HTTPS URLs can be saved");
    }
    if parsed.host_str().is_none_or(str::is_empty) {
        return invalid("url must include a host");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return invalid("url must not contain credentials");
    }
    Ok(parsed.to_string())
}

fn ipv4_is_public(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();
    !(a == 0
        || a == 10
        || a == 127
        || (a == 100 && (64..=127).contains(&b))
        || (a == 169 && b == 254)
        || (a == 172 && (16..=31).contains(&b))
        || (a == 192
            && ((b == 0 && c == 0)
                || (b == 0 && c == 2)
                || (b == 88 && c == 99)
                || b == 168
                || (b == 175 && c == 48)
                || (b == 31 && c == 196)
                || (b == 52 && c == 193)))
        || (a == 198 && ((18..=19).contains(&b) || (b == 51 && c == 100)))
        || (a == 203 && b == 0 && c == 113)
        || a >= 224)
}

fn ipv6_prefix_contains(address: Ipv6Addr, base: [u16; 8], prefix: u32) -> bool {
    debug_assert!(prefix <= 128);
    let value = u128::from(address);
    let base = base
        .iter()
        .fold(0u128, |bits, segment| (bits << 16) | u128::from(*segment));
    let shift = 128 - prefix;
    (value >> shift) == (base >> shift)
}

fn ipv6_is_public(address: Ipv6Addr) -> bool {
    if let Some(mapped) = address.to_ipv4_mapped() {
        return ipv4_is_public(mapped);
    }
    // WHATWG accepts IPv4-compatible addresses; ipaddr.js treats the whole ::/96
    // range as reserved even though it is not one of its named IPv6 ranges.
    if ipv6_prefix_contains(address, [0; 8], 96) {
        return false;
    }
    const SPECIAL: &[([u16; 8], u32)] = &[
        ([0, 0, 0, 0, 0, 0, 0, 0], 128),
        ([0xfe80, 0, 0, 0, 0, 0, 0, 0], 10),
        ([0xff00, 0, 0, 0, 0, 0, 0, 0], 8),
        ([0, 0, 0, 0, 0, 0, 0, 1], 128),
        ([0xfc00, 0, 0, 0, 0, 0, 0, 0], 7),
        ([0, 0, 0, 0, 0, 0xffff, 0, 0], 96),
        ([0xfec0, 0, 0, 0, 0, 0, 0, 0], 10),
        ([0x100, 0, 0, 0, 0, 0, 0, 0], 64),
        ([0, 0, 0, 0, 0xffff, 0, 0, 0], 96),
        ([0x64, 0xff9b, 0, 0, 0, 0, 0, 0], 96),
        ([0x64, 0xff9b, 0x1, 0, 0, 0, 0, 0], 48),
        ([0x2002, 0, 0, 0, 0, 0, 0, 0], 16),
        ([0x2001, 0, 0, 0, 0, 0, 0, 0], 32),
        ([0x2001, 0x2, 0, 0, 0, 0, 0, 0], 48),
        ([0x2001, 0x3, 0, 0, 0, 0, 0, 0], 32),
        ([0x2001, 0x4, 0x112, 0, 0, 0, 0, 0], 48),
        ([0x2620, 0x4f, 0x8000, 0, 0, 0, 0, 0], 48),
        ([0x2001, 0x10, 0, 0, 0, 0, 0, 0], 28),
        ([0x2001, 0x20, 0, 0, 0, 0, 0, 0], 28),
        ([0x2001, 0x30, 0, 0, 0, 0, 0, 0], 28),
        ([0x5f00, 0, 0, 0, 0, 0, 0, 0], 16),
        ([0x2001, 0, 0, 0, 0, 0, 0, 0], 23),
        ([0x2001, 0xdb8, 0, 0, 0, 0, 0, 0], 32),
        ([0x3fff, 0, 0, 0, 0, 0, 0, 0], 20),
    ];
    !SPECIAL
        .iter()
        .any(|(base, prefix)| ipv6_prefix_contains(address, *base, *prefix))
}

fn hostname_is_public(hostname: &str) -> bool {
    let value = hostname
        .trim_end_matches('.')
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    if let Ok(address) = value.parse::<IpAddr>() {
        return match address {
            IpAddr::V4(address) => ipv4_is_public(address),
            IpAddr::V6(address) => ipv6_is_public(address),
        };
    }
    value.contains('.')
        && !value.ends_with(".localhost")
        && !value.ends_with(".local")
        && !value.ends_with(".internal")
}

fn public_web_url(input: &str) -> ValidationResult<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.encode_utf16().count() > MAX_URL_BYTES {
        return invalid("imageUrl must be a public http(s) URL");
    }
    let parsed =
        Url::parse(trimmed).map_err(|_| CaptureValidationError::new("url could not be parsed"))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return invalid("imageUrl must be a public http(s) URL");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return invalid("imageUrl must be a public http(s) URL");
    }
    let Some(host) = parsed.host_str() else {
        return invalid("imageUrl must be a public http(s) URL");
    };
    if host.is_empty() || !hostname_is_public(host) {
        return invalid("imageUrl must be a public http(s) URL");
    }
    Ok(parsed.to_string())
}

fn cut_code_points(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

fn cut_utf16_units(value: &str, max: usize) -> String {
    let mut units = 0;
    let mut end = 0;
    for (index, char) in value.char_indices() {
        let length = char.len_utf16();
        if units + length > max {
            break;
        }
        units += length;
        end = index + char.len_utf8();
    }
    value[..end].to_string()
}

fn insert_string(object: &mut Map<String, Value>, key: &str, value: impl Into<String>) {
    object.insert(key.to_string(), Value::String(value.into()));
}

fn page_payload(object: &Map<String, Value>, url: String) -> ValidationResult<Value> {
    let title = optional_string(object, "title")?;
    let defuddled_html = optional_string(object, "defuddledHtml")?;
    let text = optional_string(object, "text")?;
    let author = optional_nullable_string(object, "author")?;
    let published_date = optional_nullable_string(object, "publishedDate")?;
    let image_urls = match object.get("imageUrls") {
        None => Vec::new(),
        Some(Value::Array(values)) => {
            let mut strings = Vec::with_capacity(values.len());
            for value in values {
                let Some(value) = value.as_str() else {
                    return invalid("imageUrls must be strings");
                };
                strings.push(value.to_string());
            }
            strings
        }
        Some(_) => return invalid("imageUrls must be an array"),
    };

    if defuddled_html
        .as_deref()
        .is_some_and(|value| value.len() > MAX_DEFUDDLED_HTML_BYTES)
    {
        return invalid("content exceeds the payload size limit");
    }
    check_length(
        author.as_ref().and_then(|value| value.as_deref()),
        MAX_AUTHOR_BYTES,
        "author",
    )?;
    check_length(
        published_date.as_ref().and_then(|value| value.as_deref()),
        MAX_PUBLISHED_DATE_BYTES,
        "publishedDate",
    )?;

    let mut payload = Map::new();
    payload.insert("version".to_string(), Value::from(1));
    insert_string(&mut payload, "kind", "page");
    insert_string(&mut payload, "url", url);
    insert_string(
        &mut payload,
        "title",
        cut_code_points(title.as_deref().unwrap_or("").trim(), 500),
    );
    insert_string(
        &mut payload,
        "defuddledHtml",
        defuddled_html.unwrap_or_default(),
    );
    insert_string(&mut payload, "text", text.unwrap_or_default());
    if let Some(author) = author.flatten().filter(|value| !value.trim().is_empty()) {
        insert_string(&mut payload, "author", author);
    }
    if let Some(published_date) = published_date {
        payload.insert(
            "publishedDate".to_string(),
            published_date.map_or(Value::Null, Value::String),
        );
    }
    payload.insert(
        "imageUrls".to_string(),
        Value::Array(image_urls.into_iter().map(Value::String).collect()),
    );
    Ok(Value::Object(payload))
}

fn quote_payload(object: &Map<String, Value>, url: String) -> ValidationResult<Value> {
    let selection = optional_string(object, "selection")?
        .unwrap_or_default()
        .trim()
        .to_string();
    if selection.is_empty() {
        return invalid("a quote needs selected text");
    }
    let attribution = optional_string(object, "attribution")?
        .unwrap_or_default()
        .trim()
        .to_string();
    let host = Url::parse(&url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_string))
        .unwrap_or_default();
    let attribution = if attribution.is_empty() {
        host.strip_prefix("www.")
            .unwrap_or(host.as_str())
            .to_string()
    } else {
        attribution
    };

    let mut payload = Map::new();
    payload.insert("version".to_string(), Value::from(1));
    insert_string(&mut payload, "kind", "quote");
    insert_string(&mut payload, "url", url);
    insert_string(
        &mut payload,
        "selection",
        cut_utf16_units(&selection, 1_500),
    );
    insert_string(
        &mut payload,
        "attribution",
        cut_utf16_units(&attribution, 240),
    );
    Ok(Value::Object(payload))
}

fn image_payload(object: &Map<String, Value>, url: String) -> ValidationResult<Value> {
    let image_url = optional_string(object, "imageUrl")?.unwrap_or_default();
    let image_url = public_web_url(&image_url)?;
    let alt = optional_string(object, "alt")?.unwrap_or_default();

    let mut payload = Map::new();
    payload.insert("version".to_string(), Value::from(1));
    insert_string(&mut payload, "kind", "image");
    insert_string(&mut payload, "url", url);
    insert_string(&mut payload, "imageUrl", image_url);
    insert_string(&mut payload, "alt", cut_utf16_units(alt.trim(), 240));
    Ok(Value::Object(payload))
}

pub fn validate_capture_payload(bytes: &[u8]) -> ValidationResult<Value> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| CaptureValidationError::new("request body must be a JSON capture object"))?;
    let Some(object) = value.as_object() else {
        return invalid("request body must be a JSON capture object");
    };
    let version = object.get("version").and_then(|value| {
        value.as_u64().or_else(|| {
            value
                .as_f64()
                .filter(|number| number.fract() == 0.0 && *number >= 0.0 && *number <= 255.0)
                .map(|number| number as u64)
        })
    });
    let Some(version) = version else {
        return invalid("unsupported payload version");
    };
    if version != 1 {
        return invalid("unsupported payload version");
    }
    let Some(kind) = object.get("kind").and_then(Value::as_str) else {
        return invalid("unsupported payload kind");
    };

    if kind == "note" {
        let text = optional_string(object, "text")?.unwrap_or_default();
        if text.trim().is_empty() {
            return invalid("a note needs text");
        }
        let mut payload = Map::new();
        payload.insert("version".to_string(), Value::from(1));
        insert_string(&mut payload, "kind", "note");
        insert_string(&mut payload, "text", text);
        return Ok(Value::Object(payload));
    }

    let url = optional_string(object, "url")?;
    let Some(url) = url else {
        return invalid("url is required");
    };
    let url = validate_capture_url(&url)?;
    match kind {
        "quote" => quote_payload(object, url),
        "image" => image_payload(object, url),
        "page" => page_payload(object, url),
        _ => invalid("unsupported payload kind"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn fixture(name: &str) -> Value {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../packages/contracts/fixtures/inbox")
            .join(name);
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    }

    fn fixture_payload(name: &str) -> Value {
        fixture(name)["payload"].clone()
    }

    fn repository_file(relative: &str) -> String {
        fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../")
                .join(relative),
        )
        .unwrap()
    }

    #[test]
    fn capture_limits_match_the_shared_contract_and_receiver() {
        let contract = repository_file("packages/contracts/src/capture.ts");
        assert!(contract
            .contains("title: (value: string) => Array.from(value).slice(0, 500).join(\"\")"));
        assert!(contract.contains("quote: (value: string) => cutUtf16Units(value, 1_500)"));
        assert!(contract.contains("attribution: (value: string) => cutUtf16Units(value, 240)"));
        assert!(!contract.contains("quote: (value: string) => value.slice(0, 1500)"));
        assert!(!contract.contains("attribution: (value: string) => value.slice(0, 240)"));

        let receiver = repository_file("apps/desktop/src/capture/payload.ts");
        assert!(receiver.contains("rejectMalformedJsonUnicode"));
        assert!(receiver.contains("export const MAX_JSON_BYTES = 5 * 1024 * 1024"));
        assert!(receiver.contains("const MAX_DEFUDDLED_HTML_BYTES = 2 * 1024 * 1024"));
        assert!(receiver.contains("Buffer.byteLength(trimmed, \"utf8\") > 8_192"));
        assert!(receiver.contains("checkLength(request.author, 240, \"author\")"));
        assert!(receiver.contains("checkLength(request.publishedDate, 64, \"publishedDate\")"));
    }

    #[test]
    fn valid_shared_fixture_payloads_validate_without_changing_shape() {
        for name in [
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.json",
            "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.json",
            "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc.json",
            "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd.json",
        ] {
            let payload = fixture_payload(name);
            let bytes = serde_json::to_vec(&payload).unwrap();
            assert_eq!(validate_capture_payload(&bytes).unwrap(), payload, "{name}");
        }
    }

    #[test]
    fn payload_validation_matches_the_receiver_rules() {
        let long_title = serde_json::json!({
            "version": 1,
            "kind": "page",
            "url": "https://example.com/",
            "title": "t".repeat(600),
            "defuddledHtml": "",
            "text": ""
        });
        let validated =
            validate_capture_payload(&serde_json::to_vec(&long_title).unwrap()).unwrap();
        assert_eq!(validated["title"].as_str().unwrap().chars().count(), 500);

        let loopback_page = serde_json::json!({
            "version": 1,
            "kind": "page",
            "url": "http://127.0.0.1:3000/dev-notes"
        });
        assert!(validate_capture_payload(&serde_json::to_vec(&loopback_page).unwrap()).is_ok());

        let fractional_integer_version = serde_json::json!({
            "version": 1.0,
            "kind": "note",
            "text": "a note"
        });
        assert!(validate_capture_payload(
            &serde_json::to_vec(&fractional_integer_version).unwrap()
        )
        .is_ok());

        let author_too_many_bytes = serde_json::json!({
            "version": 1,
            "kind": "page",
            "url": "https://example.com/",
            "author": "é".repeat(121)
        });
        assert!(
            validate_capture_payload(&serde_json::to_vec(&author_too_many_bytes).unwrap()).is_err()
        );

        let quote = serde_json::json!({
            "version": 1,
            "kind": "quote",
            "url": "https://www.example.com/essay",
            "selection": format!("  {}  ", "q".repeat(1_600)),
            "attribution": ""
        });
        let validated = validate_capture_payload(&serde_json::to_vec(&quote).unwrap()).unwrap();
        assert_eq!(validated["selection"].as_str().unwrap().len(), 1_500);
        assert_eq!(validated["attribution"], "example.com");
    }

    #[test]
    fn invalid_payloads_are_rejected_before_the_inbox() {
        for payload in [
            serde_json::json!({"version": 1, "kind": "page", "url": "javascript:alert(1)"}),
            serde_json::json!({"version": 1, "kind": "page", "url": "ftp://example.com/file"}),
            serde_json::json!({"version": 1, "kind": "page", "url": "https://user:pass@example.com/"}),
            serde_json::json!({"version": 2, "kind": "page", "url": "https://example.com/"}),
            serde_json::json!({"version": 1, "kind": "selection", "url": "https://example.com/"}),
            serde_json::json!({"version": 1, "kind": "quote", "url": "https://example.com/", "selection": "   "}),
            serde_json::json!({"version": 1, "kind": "image", "url": "https://example.com/", "imageUrl": "http://127.0.0.1/a.png"}),
            serde_json::json!({"version": 1, "kind": "image", "url": "https://example.com/", "imageUrl": "data:image/png,x"}),
            serde_json::json!({"version": 1.5, "kind": "page", "url": "https://example.com/"}),
            serde_json::json!({"version": 1, "kind": "page", "url": "https://example.com/", "title": 5}),
        ] {
            assert!(
                validate_capture_payload(&serde_json::to_vec(&payload).unwrap()).is_err(),
                "{payload}"
            );
        }
    }

    #[test]
    fn public_image_hosts_match_the_apps_reserved_ip_ranges() {
        for public in [
            "8.8.8.8",
            "192.0.1.10",
            "2001:4860:4860::8888",
            "example.com",
        ] {
            assert!(hostname_is_public(public), "{public}");
        }
        for reserved in [
            "0.0.0.1",
            "10.0.0.1",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.0.1",
            "172.16.0.1",
            "192.0.0.1",
            "192.0.2.1",
            "192.31.196.1",
            "192.52.193.1",
            "192.88.99.1",
            "192.168.0.1",
            "192.175.48.1",
            "198.18.0.1",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.1",
            "240.0.0.1",
            "localhost",
            "host.localhost",
            "host.local",
            "host.internal",
            "router",
            "::",
            "::1",
            "::127.0.0.1",
            "::ffff:127.0.0.1",
            "64:ff9b::127.0.0.1",
            "64:ff9b:1::1",
            "100::1",
            "2001::1",
            "2001:2::1",
            "2001:3::1",
            "2001:4:112::1",
            "2001:10::1",
            "2001:20::1",
            "2001:30::1",
            "2001:db8::1",
            "2002::1",
            "2620:4f:8000::1",
            "3fff::1",
            "5f00::1",
            "fc00::1",
            "fe80::1",
            "fec0::1",
            "ff00::1",
        ] {
            assert!(!hostname_is_public(reserved), "{reserved}");
        }
    }

    #[test]
    fn malformed_shared_fixture_is_not_valid_json() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../packages/contracts/fixtures/inbox/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee.json");
        let bytes = fs::read(path).unwrap();
        assert!(serde_json::from_slice::<Value>(&bytes).is_err());
        assert!(validate_capture_payload(&bytes).is_err());
    }

    #[test]
    fn json_boundary_rejects_isolated_surrogates_and_preserves_paired_unicode() {
        let escaped_pair = br#"{"version":1,"kind":"quote","url":"https://example.com/","selection":"valid \ud83e\udd80","attribution":"crab"}"#;
        let validated = validate_capture_payload(escaped_pair).unwrap();
        assert_eq!(validated["selection"], "valid 🦀");

        for bytes in [
            br#"{"version":1,"kind":"quote","url":"https://example.com/","selection":"broken \ud83e","attribution":""}"#.as_slice(),
            br#"{"version":1,"kind":"note","text":"keep","unused":"\udc00"}"#.as_slice(),
            br#"{"version":1,"kind":"note","text":"keep","unused\ud800":1}"#.as_slice(),
        ] {
            assert!(validate_capture_payload(bytes).is_err());
        }
    }

    #[test]
    fn utf16_caps_match_the_shared_fixture() {
        let fixture: Value = serde_json::from_str(&repository_file(
            "packages/contracts/fixtures/capture/utf16-truncation.json",
        ))
        .unwrap();
        for vector in fixture
            .as_object()
            .unwrap()
            .values()
            .flat_map(|vectors| vectors.as_array().unwrap())
        {
            let input = vector["input"].as_str().unwrap();
            let max = vector["maxUtf16Units"].as_u64().unwrap() as usize;
            let expected = vector["expected"].as_str().unwrap();
            assert_eq!(
                cut_utf16_units(input, max),
                expected,
                "{}",
                vector["name"].as_str().unwrap()
            );
        }
    }

    #[test]
    fn utf16_caps_do_not_split_a_code_point() {
        let value = format!("{}🦀", "a".repeat(1_499));
        let cut = cut_utf16_units(&value, 1_500);
        assert_eq!(cut, "a".repeat(1_499));
        assert_eq!(cut.encode_utf16().count(), 1_499);
        assert!(!cut.ends_with('🦀'));

        let fitting = format!("{}🦀", "a".repeat(1_498));
        assert_eq!(cut_utf16_units(&fitting, 1_500), fitting);
    }
}
