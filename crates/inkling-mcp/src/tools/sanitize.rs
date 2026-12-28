//! Input length limits, UTF-8 pagination, path redaction, and camelCase response types.

use inkling_protocol::LibraryCard;
use rmcp::ErrorData as McpError;
use serde::Serialize;

const DEFAULT_TOOL_LIMIT: u32 = 20;
const MAX_TOOL_LIMIT: u32 = 100;

/// Maximum byte length for an MCP search query string.
pub const MAX_MCP_QUERY_BYTES: usize = 512;
/// Maximum byte length for an MCP item/entity ID or pagination cursor.
pub const MAX_MCP_ID_BYTES: usize = 256;
/// Maximum byte length for an MCP title, attribution, or file name.
pub const MAX_MCP_TITLE_BYTES: usize = 512;
/// Maximum byte length for an MCP URL argument.
pub const MAX_MCP_URL_BYTES: usize = 4_096;
/// Maximum byte length for an MCP note or quote text payload (256 KiB).
pub const MAX_MCP_TEXT_BYTES: usize = 256 * 1024;
/// Maximum base64 input byte length accepted by `save_file` (16 MiB).
pub const MAX_MCP_BASE64_BYTES: usize = 16 * 1024 * 1024;

/// Rejects an MCP tool string argument exceeding `max_bytes`.
pub fn validate_tool_input_bytes(
    field: &str,
    value: &str,
    max_bytes: usize,
) -> Result<(), McpError> {
    if value.len() > max_bytes {
        return Err(McpError::invalid_params(
            format!("{field} exceeds maximum length of {max_bytes} bytes"),
            None,
        ));
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct McpCardSummary<'a> {
    pub(super) id: &'a str,
    pub(super) kind: &'a str,
    pub(super) title: Option<&'a str>,
    pub(super) url: Option<&'a str>,
    pub(super) excerpt: Option<&'a str>,
    pub(super) saved_at: i64,
}

#[derive(Serialize)]
pub(super) struct McpSearchResponse<'a> {
    pub(super) items: Vec<McpCardSummary<'a>>,
}

#[derive(Serialize)]
pub(super) struct McpListResponse<'a> {
    pub(super) items: Vec<McpCardSummary<'a>>,
    pub(super) next: Option<&'a str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct McpItemResponse<'a> {
    pub(super) id: &'a str,
    pub(super) kind: &'a str,
    pub(super) title: Option<&'a str>,
    pub(super) url: Option<&'a str>,
    pub(super) note: &'a str,
    pub(super) text: &'a str,
    pub(super) text_offset: usize,
    pub(super) text_length: usize,
    pub(super) next_text_offset: Option<usize>,
    pub(super) spaces: &'a [String],
    pub(super) has_image: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct McpBinaryAssetResponse<'a> {
    pub(super) file_name: &'a str,
    pub(super) mime_type: &'static str,
    pub(super) base64_bytes: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct McpSpaceSummary<'a> {
    pub(super) id: &'a str,
    pub(super) name: &'a str,
    pub(super) smart: bool,
    pub(super) item_count: Option<u64>,
}

#[derive(Serialize)]
pub(super) struct McpSpacesResponse<'a> {
    pub(super) spaces: Vec<McpSpaceSummary<'a>>,
}

#[derive(Serialize)]
pub(super) struct McpSaveResponse<'a> {
    pub(super) id: &'a str,
    pub(super) status: &'static str,
}

pub(super) fn build_card_summaries<'a>(
    cards: &'a [LibraryCard],
    kind_filter: Option<&str>,
) -> Vec<McpCardSummary<'a>> {
    let mut items = Vec::with_capacity(cards.len());
    for card in cards {
        if kind_filter.is_none_or(|k| card.kind.as_str() == k) {
            items.push(McpCardSummary {
                id: &card.id,
                kind: &card.kind,
                title: card.title.as_deref(),
                url: card.source_url.as_deref(),
                excerpt: card.description.as_deref(),
                saved_at: card.created_at,
            });
        }
    }
    items
}

pub(super) fn slice_utf8_char_page(
    text: &str,
    requested_offset: usize,
    page_size: usize,
) -> (&str, usize, usize, Option<usize>) {
    let mut start_byte = text.len();
    let mut end_byte = text.len();
    let mut total_chars = 0_usize;
    let end_char = requested_offset.saturating_add(page_size);

    for (byte_idx, _) in text.char_indices() {
        if total_chars == requested_offset {
            start_byte = byte_idx;
        }
        if total_chars == end_char {
            end_byte = byte_idx;
        }
        total_chars += 1;
    }

    let offset = requested_offset.min(total_chars);
    let slice = if start_byte < end_byte {
        &text[start_byte..end_byte]
    } else {
        ""
    };
    let next_offset = (offset.saturating_add(page_size) < total_chars)
        .then_some(offset.saturating_add(page_size));
    (slice, offset, total_chars, next_offset)
}

/// Maximum byte length for sanitized MCP error messages returned to external agents.
const MAX_MCP_ERROR_BYTES: usize = 256;

/// Sanitizes an error message before returning it over MCP by redacting Unix absolute paths,
/// Windows drive paths, and UNC network paths so internal filesystem layout is never disclosed.
#[must_use]
pub fn sanitize_mcp_error_message(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_MCP_ERROR_BYTES));
    for (idx, token) in raw.split_whitespace().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        let cleaned = token.trim_matches(|c: char| {
            matches!(c, '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';' | ':')
        });
        if looks_like_filesystem_path(cleaned) {
            out.push_str("<redacted-path>");
        } else {
            out.push_str(token);
        }
        if out.len() >= MAX_MCP_ERROR_BYTES {
            out.truncate(out.floor_char_boundary(MAX_MCP_ERROR_BYTES));
            break;
        }
    }
    if out.is_empty() {
        "internal operation failed".to_owned()
    } else {
        out
    }
}

#[must_use]
fn looks_like_filesystem_path(token: &str) -> bool {
    // Unix absolute paths such as `/Users/alice/...`, `/var/lib/...`, `/tmp/foo`
    if token.starts_with('/') && token.len() > 1 && token[1..].contains('/') {
        return true;
    }
    // Windows drive paths (`C:\...` or `C:/...`)
    let bytes = token.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
    {
        return true;
    }
    // UNC paths (`\\server\share`)
    if token.starts_with("\\\\") && token.len() > 2 {
        return true;
    }
    false
}

pub(super) fn sanitized_internal_error(err: &impl std::fmt::Display) -> McpError {
    McpError::internal_error(sanitize_mcp_error_message(&err.to_string()), None)
}

pub(super) fn sanitized_invalid_params(err: &impl std::fmt::Display) -> McpError {
    McpError::invalid_params(sanitize_mcp_error_message(&err.to_string()), None)
}

pub(super) fn serialize_tool_json<T: Serialize>(value: &T) -> Result<String, McpError> {
    serde_json::to_string(value).map_err(|e| sanitized_internal_error(&e))
}

/// Clamps MCP list/search `limit` parameters into `1..=100`, defaulting to `20`.
#[must_use]
pub fn clamp_tool_limit(limit: Option<u32>) -> u32 {
    limit.unwrap_or(DEFAULT_TOOL_LIMIT).clamp(1, MAX_TOOL_LIMIT)
}
