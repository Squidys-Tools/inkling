use serde::{Deserialize, Serialize};

/// Loopback ports the app receiver probes in order.
pub const CAPTURE_RECEIVER_PORTS: [u16; 3] = [17872, 27872, 37872];

const MAX_TITLE_CHARS: usize = 500;
const MAX_QUOTE_UTF16_UNITS: usize = 1_500;
const MAX_ATTRIBUTION_UTF16_UNITS: usize = 240;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageCapturePayloadV1 {
    pub version: u8,
    pub url: String,
    pub title: String,
    pub defuddled_html: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_date: Option<String>,
    #[serde(default)]
    pub image_urls: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteCapturePayloadV1 {
    pub version: u8,
    pub url: String,
    pub selection: String,
    pub attribution: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageCapturePayloadV1 {
    pub version: u8,
    pub url: String,
    pub image_url: String,
    pub alt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextNoteCapturePayloadV1 {
    pub version: u8,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum CapturePayloadV1 {
    Page(PageCapturePayloadV1),
    Quote(QuoteCapturePayloadV1),
    Image(ImageCapturePayloadV1),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum CaptureIntentPayloadV1 {
    Page(PageCapturePayloadV1),
    Quote(QuoteCapturePayloadV1),
    Image(ImageCapturePayloadV1),
    Note(TextNoteCapturePayloadV1),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureIntentV1 {
    pub version: u8,
    pub received_at: String,
    pub source: String,
    pub payload: CaptureIntentPayloadV1,
}

pub type CaptureIntent = CaptureIntentV1;

/// Truncates a string to at most `max_units` UTF-16 code units without splitting
/// a Unicode scalar value (matching JavaScript `String.prototype.slice` safety).
fn cut_utf16_units(value: &str, max_units: usize) -> String {
    // Every Unicode scalar value has len_utf16() <= len_utf8(), so strings whose
    // byte length is within `max_units` never need scanning or truncation.
    if value.len() <= max_units {
        return value.to_owned();
    }
    if value.as_bytes()[..max_units].is_ascii() {
        return value[..max_units].to_owned();
    }
    let mut used = 0usize;
    let mut end = 0usize;
    for (idx, ch) in value.char_indices() {
        let units = ch.len_utf16();
        if used + units > max_units {
            break;
        }
        used += units;
        end = idx + ch.len_utf8();
    }
    value[..end].to_owned()
}

/// Truncates a capture title to 500 Unicode scalar values.
pub fn cut_title(value: &str) -> String {
    if value.len() <= MAX_TITLE_CHARS {
        return value.to_owned();
    }
    if value.as_bytes()[..MAX_TITLE_CHARS].is_ascii() {
        return value[..MAX_TITLE_CHARS].to_owned();
    }
    let end = value
        .char_indices()
        .nth(MAX_TITLE_CHARS)
        .map_or(value.len(), |(idx, _)| idx);
    value[..end].to_owned()
}

/// Truncates a quote selection to 1,500 UTF-16 code units.
pub fn cut_quote(value: &str) -> String {
    cut_utf16_units(value, MAX_QUOTE_UTF16_UNITS)
}

/// Truncates a quote attribution to 240 UTF-16 code units.
pub fn cut_attribution(value: &str) -> String {
    cut_utf16_units(value, MAX_ATTRIBUTION_UTF16_UNITS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_utf16_never_splits_surrogate_pairs() {
        let prefix = "a".repeat(239);
        let with_emoji = format!("{prefix}🦑tail");
        let cut = cut_attribution(&with_emoji);
        assert_eq!(cut.len(), 239);
        assert_eq!(cut, prefix);
    }

    #[test]
    fn capture_payload_round_trips_tagged_json() {
        let payload = CaptureIntentPayloadV1::Quote(QuoteCapturePayloadV1 {
            version: 1,
            url: "https://example.com".to_owned(),
            selection: "hello world".to_owned(),
            attribution: "Example".to_owned(),
        });
        let json = serde_json::to_value(&payload).expect("serialize");
        assert_eq!(json["kind"], "quote");
        let back: CaptureIntentPayloadV1 = serde_json::from_value(json).expect("deserialize");
        assert_eq!(back, payload);
    }

    #[test]
    fn cut_title_and_quote_handle_short_boundary_and_multibyte_strings() {
        assert_eq!(cut_title("short"), "short");
        let exact = "é".repeat(MAX_TITLE_CHARS);
        assert_eq!(cut_title(&exact), exact);
        let over = format!("{exact}extra");
        assert_eq!(cut_title(&over), exact);

        let short_quote = "hello world";
        assert_eq!(cut_quote(short_quote), short_quote);
        let long_quote = "a".repeat(MAX_QUOTE_UTF16_UNITS + 50);
        assert_eq!(cut_quote(&long_quote).len(), MAX_QUOTE_UTF16_UNITS);
    }
}

#[cfg(test)]
mod port_tests {
    use super::CAPTURE_RECEIVER_PORTS;

    /// The extension and the settings panel read the TypeScript list, the app this one.
    #[test]
    fn the_extension_and_the_app_agree_on_the_receiver_ports() {
        let shared = include_str!("../../../packages/inkling-library-core/src/capture.ts");
        let ports = CAPTURE_RECEIVER_PORTS.map(|p| p.to_string()).join(", ");
        assert!(
            shared.contains(&format!("captureReceiverPorts = [{ports}];")),
            "packages/inkling-library-core/src/capture.ts must list {ports}"
        );
    }
}
