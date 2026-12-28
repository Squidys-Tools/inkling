use crate::params::{
    GetItemParams, IdOnlyParams, ListParams, SaveFileParams, SaveLinkParams, SaveNoteParams,
    SaveQuoteParams, SearchParams,
};
use base64::Engine as _;
use inkling_ai::Embedder;
use inkling_core::{LibraryPaths, parse_safe_http_url};
use inkling_db::LibraryDb;
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput};
use inkling_protocol::{AGENT_TEXT_PAGE, CardScope, LibraryCard, SpaceKind};
use inkling_search::{SearchOptions, search_library};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{ServerCapabilities, ServerConfig};
use rmcp::{ErrorData as McpError, ServerHandler, tool, tool_handler, tool_router};
use serde::Serialize;
use serde_json::{Map, Value};
use std::sync::Arc;

const SETTING_AGENT_READ: &str = "agent_access_read";
const SETTING_AGENT_SAVE: &str = "agent_access_save";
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
struct McpCardSummary<'a> {
    id: &'a str,
    kind: &'a str,
    title: Option<&'a str>,
    url: Option<&'a str>,
    excerpt: Option<&'a str>,
    saved_at: i64,
}

#[derive(Serialize)]
struct McpSearchResponse<'a> {
    items: Vec<McpCardSummary<'a>>,
}

#[derive(Serialize)]
struct McpListResponse<'a> {
    items: Vec<McpCardSummary<'a>>,
    next: Option<&'a str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct McpItemResponse<'a> {
    id: &'a str,
    kind: &'a str,
    title: Option<&'a str>,
    url: Option<&'a str>,
    note: &'a str,
    text: &'a str,
    text_offset: usize,
    text_length: usize,
    next_text_offset: Option<usize>,
    spaces: &'a [String],
    has_image: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct McpBinaryAssetResponse<'a> {
    file_name: &'a str,
    mime_type: &'static str,
    base64_bytes: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct McpSpaceSummary<'a> {
    id: &'a str,
    name: &'a str,
    smart: bool,
    item_count: Option<u64>,
}

#[derive(Serialize)]
struct McpSpacesResponse<'a> {
    spaces: Vec<McpSpaceSummary<'a>>,
}

#[derive(Serialize)]
struct McpSaveResponse<'a> {
    id: &'a str,
    status: &'static str,
}

fn build_card_summaries<'a>(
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

fn slice_utf8_char_page(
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

fn sanitized_internal_error(err: &impl std::fmt::Display) -> McpError {
    McpError::internal_error(sanitize_mcp_error_message(&err.to_string()), None)
}

fn sanitized_invalid_params(err: &impl std::fmt::Display) -> McpError {
    McpError::invalid_params(sanitize_mcp_error_message(&err.to_string()), None)
}

fn serialize_tool_json<T: Serialize>(value: &T) -> Result<String, McpError> {
    serde_json::to_string(value).map_err(|e| sanitized_internal_error(&e))
}

/// Clamps MCP list/search `limit` parameters into `1..=100`, defaulting to `20`.
#[must_use]
pub fn clamp_tool_limit(limit: Option<u32>) -> u32 {
    limit.unwrap_or(DEFAULT_TOOL_LIMIT).clamp(1, MAX_TOOL_LIMIT)
}

/// Shared MCP server handler backed directly by `inkling-db` (`SeaORM`) and `LibraryPaths`.
#[derive(Clone)]
pub struct InklingMcpServer {
    db: Arc<LibraryDb>,
    paths: Arc<LibraryPaths>,
    embedder: Arc<dyn Embedder>,
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

impl std::fmt::Debug for InklingMcpServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InklingMcpServer").finish_non_exhaustive()
    }
}

impl InklingMcpServer {
    #[must_use]
    pub fn new(db: Arc<LibraryDb>, paths: Arc<LibraryPaths>, embedder: Arc<dyn Embedder>) -> Self {
        Self {
            db,
            paths,
            embedder,
            tool_router: Self::tool_router(),
        }
    }

    async fn is_setting_enabled(&self, key: &str) -> Result<bool, McpError> {
        Ok(self
            .db
            .get_setting(key)
            .await
            .map_err(|e| sanitized_internal_error(&e))?
            .is_some_and(|v| {
                let trimmed = v.trim();
                trimmed.eq_ignore_ascii_case("true") || trimmed == "1"
            }))
    }

    async fn require_read(&self) -> Result<(), McpError> {
        if !self.is_setting_enabled(SETTING_AGENT_READ).await? {
            return Err(McpError::invalid_request(
                "agent read access is turned off in Settings",
                None,
            ));
        }
        Ok(())
    }

    async fn require_save(&self) -> Result<(), McpError> {
        if !self.is_setting_enabled(SETTING_AGENT_SAVE).await? {
            return Err(McpError::invalid_request(
                "agent save access is turned off in Settings",
                None,
            ));
        }
        Ok(())
    }
}

#[tool_router]
impl InklingMcpServer {
    #[tool(description = "Search the user's Inkling library by text or color")]
    async fn search(
        &self,
        Parameters(params): Parameters<SearchParams>,
    ) -> Result<String, McpError> {
        self.require_read().await?;
        validate_tool_input_bytes("query", &params.query, MAX_MCP_QUERY_BYTES)?;
        if let Some(ref kind) = params.kind {
            validate_tool_input_bytes("kind", kind, MAX_MCP_ID_BYTES)?;
        }
        let query = params.query.trim();
        if query.is_empty() {
            return Ok("{\"items\":[]}".to_owned());
        }
        let limit = clamp_tool_limit(params.limit);
        let options = SearchOptions {
            limit,
            semantic: true,
            instant: false,
        };
        let cards = search_library(&self.db, Some(&self.embedder), query, &options)
            .await
            .map_err(|e| sanitized_internal_error(&e))?;
        let items = build_card_summaries(&cards, params.kind.as_deref());
        serialize_tool_json(&McpSearchResponse { items })
    }

    #[tool(description = "List recent items in the Inkling library (newest first)")]
    async fn list(&self, Parameters(params): Parameters<ListParams>) -> Result<String, McpError> {
        self.require_read().await?;
        if let Some(ref cursor) = params.cursor {
            validate_tool_input_bytes("cursor", cursor, MAX_MCP_ID_BYTES)?;
        }
        let limit = clamp_tool_limit(params.limit);
        let page = self
            .db
            .list_cards(&CardScope::Active {}, params.cursor.as_deref(), limit)
            .await
            .map_err(|e| sanitized_internal_error(&e))?;
        let items = build_card_summaries(&page.cards, None);
        serialize_tool_json(&McpListResponse {
            items,
            next: page.next.as_deref(),
        })
    }

    #[tool(description = "Read a full item record and a bounded page of its text")]
    async fn get_item(
        &self,
        Parameters(params): Parameters<GetItemParams>,
    ) -> Result<String, McpError> {
        self.require_read().await?;
        validate_tool_input_bytes("id", &params.id, MAX_MCP_ID_BYTES)?;
        let Some(item) = self
            .db
            .get_item(&params.id)
            .await
            .map_err(|e| sanitized_internal_error(&e))?
        else {
            return Err(McpError::invalid_params("item not found", None));
        };
        let spaces = self
            .db
            .item_spaces(&params.id)
            .await
            .map_err(|e| sanitized_internal_error(&e))?;
        let page_size = usize::try_from(AGENT_TEXT_PAGE).unwrap_or(20_000);
        let (slice, offset, total_chars, next_offset) = slice_utf8_char_page(
            &item.detail.body,
            params.text_offset.unwrap_or(0),
            page_size,
        );
        serialize_tool_json(&McpItemResponse {
            id: &item.detail.id,
            kind: &item.detail.kind,
            title: item.detail.title.as_deref(),
            url: item.detail.source_url.as_deref(),
            note: &item.detail.note,
            text: slice,
            text_offset: offset,
            text_length: total_chars,
            next_text_offset: next_offset,
            spaces: &spaces,
            has_image: item.detail.thumbnail_path.is_some(),
        })
    }

    #[tool(description = "Fetch an item's thumbnail image encoded as base64")]
    async fn get_image(
        &self,
        Parameters(params): Parameters<IdOnlyParams>,
    ) -> Result<String, McpError> {
        self.require_read().await?;
        validate_tool_input_bytes("id", &params.id, MAX_MCP_ID_BYTES)?;
        let Some(item) = self
            .db
            .get_item(&params.id)
            .await
            .map_err(|e| sanitized_internal_error(&e))?
        else {
            return Err(McpError::invalid_params("item not found", None));
        };
        let Some(rel) = item.detail.thumbnail_path else {
            return Err(McpError::invalid_params(
                "item has no thumbnail image",
                None,
            ));
        };
        let resolved = self
            .paths
            .resolve_existing_asset(&rel)
            .map_err(|e| sanitized_invalid_params(&e))?;
        let bytes = tokio::fs::read(&resolved)
            .await
            .map_err(|_| McpError::internal_error("failed to read asset file", None))?;
        serialize_tool_json(&McpBinaryAssetResponse {
            file_name: resolved
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("thumb.png"),
            mime_type: "image/png",
            base64_bytes: base64::engine::general_purpose::STANDARD.encode(bytes),
        })
    }

    #[tool(description = "Fetch an item's stored local asset file encoded as base64")]
    async fn get_file(
        &self,
        Parameters(params): Parameters<IdOnlyParams>,
    ) -> Result<String, McpError> {
        self.require_read().await?;
        validate_tool_input_bytes("id", &params.id, MAX_MCP_ID_BYTES)?;
        let Some(item) = self
            .db
            .get_item(&params.id)
            .await
            .map_err(|e| sanitized_internal_error(&e))?
        else {
            return Err(McpError::invalid_params("item not found", None));
        };
        let Some(rel) = item.detail.local_asset_path else {
            return Err(McpError::invalid_params(
                "item has no local asset file",
                None,
            ));
        };
        let resolved = self
            .paths
            .resolve_existing_asset(&rel)
            .map_err(|e| sanitized_invalid_params(&e))?;
        let bytes = tokio::fs::read(&resolved)
            .await
            .map_err(|_| McpError::internal_error("failed to read asset file", None))?;
        serialize_tool_json(&McpBinaryAssetResponse {
            file_name: resolved
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("asset.bin"),
            mime_type: "application/octet-stream",
            base64_bytes: base64::engine::general_purpose::STANDARD.encode(bytes),
        })
    }

    #[tool(description = "List all Spaces in the user's Inkling library")]
    async fn list_spaces(&self) -> Result<String, McpError> {
        self.require_read().await?;
        let spaces = self
            .db
            .list_spaces()
            .await
            .map_err(|e| sanitized_internal_error(&e))?;
        let mut payload = Vec::with_capacity(spaces.len());
        for space in &spaces {
            payload.push(McpSpaceSummary {
                id: &space.id,
                name: &space.name,
                smart: space.kind == SpaceKind::Smart,
                item_count: space.item_count,
            });
        }
        serialize_tool_json(&McpSpacesResponse { spaces: payload })
    }

    #[tool(description = "Save a public HTTP(S) URL to the user's Inkling library")]
    async fn save_link(
        &self,
        Parameters(params): Parameters<SaveLinkParams>,
    ) -> Result<String, McpError> {
        self.require_save().await?;
        validate_tool_input_bytes("url", &params.url, MAX_MCP_URL_BYTES)?;
        if let Some(ref title) = params.title {
            validate_tool_input_bytes("title", title, MAX_MCP_TITLE_BYTES)?;
        }
        let validated =
            parse_safe_http_url(&params.url).map_err(|e| sanitized_invalid_params(&e))?;
        let captured = self
            .db
            .capture_url(CaptureUrlInput {
                source_url: validated.into(),
                capture_source: Some("mcp".to_owned()),
                title: params.title,
            })
            .await
            .map_err(|e| sanitized_internal_error(&e))?;
        serialize_tool_json(&McpSaveResponse {
            id: &captured.detail.id,
            status: if captured.existing {
                "existing"
            } else {
                "created"
            },
        })
    }

    #[tool(description = "Save a Markdown note to the user's Inkling library")]
    async fn save_note(
        &self,
        Parameters(params): Parameters<SaveNoteParams>,
    ) -> Result<String, McpError> {
        self.require_save().await?;
        if let Some(ref title) = params.title {
            validate_tool_input_bytes("title", title, MAX_MCP_TITLE_BYTES)?;
        }
        validate_tool_input_bytes("text", &params.text, MAX_MCP_TEXT_BYTES)?;
        let captured = self
            .db
            .create_note(CreateNoteInput {
                title: params.title,
                body: params.text,
                metadata: None,
                sample: Some(false),
            })
            .await
            .map_err(|e| sanitized_internal_error(&e))?;
        serialize_tool_json(&McpSaveResponse {
            id: &captured.detail.id,
            status: "created",
        })
    }

    #[tool(description = "Save a quote with optional attribution and source URL")]
    async fn save_quote(
        &self,
        Parameters(params): Parameters<SaveQuoteParams>,
    ) -> Result<String, McpError> {
        self.require_save().await?;
        validate_tool_input_bytes("text", &params.text, MAX_MCP_TEXT_BYTES)?;
        if let Some(ref attr) = params.attribution {
            validate_tool_input_bytes("attribution", attr, MAX_MCP_TITLE_BYTES)?;
        }
        if let Some(ref raw) = params.url {
            validate_tool_input_bytes("url", raw, MAX_MCP_URL_BYTES)?;
        }
        let source_url = match params.url {
            Some(ref raw) => Some(
                parse_safe_http_url(raw)
                    .map_err(|e| sanitized_invalid_params(&e))?
                    .into(),
            ),
            None => None,
        };
        let captured = self
            .db
            .create_quote(CreateQuoteInput {
                body: params.text,
                attribution: params.attribution,
                source_url,
                metadata: None,
                sample: Some(false),
            })
            .await
            .map_err(|e| sanitized_internal_error(&e))?;
        serialize_tool_json(&McpSaveResponse {
            id: &captured.detail.id,
            status: "created",
        })
    }

    #[tool(description = "Save a base64-encoded file into the user's Inkling library")]
    async fn save_file(
        &self,
        Parameters(params): Parameters<SaveFileParams>,
    ) -> Result<String, McpError> {
        self.require_save().await?;
        validate_tool_input_bytes("file_name", &params.file_name, MAX_MCP_TITLE_BYTES)?;
        validate_tool_input_bytes("base64_bytes", &params.base64_bytes, MAX_MCP_BASE64_BYTES)?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(params.base64_bytes.as_bytes())
            .map_err(|e| McpError::invalid_params(format!("invalid base64: {e}"), None))?;
        let captured = self
            .db
            .create_note(CreateNoteInput {
                title: Some(params.file_name.clone()),
                body: String::new(),
                metadata: Some({
                    let mut meta = Map::with_capacity(2);
                    meta.insert(
                        "fileName".to_owned(),
                        Value::String(params.file_name.clone()),
                    );
                    meta.insert("byteLength".to_owned(), Value::from(bytes.len()));
                    meta
                }),
                sample: Some(false),
            })
            .await
            .map_err(|e| sanitized_internal_error(&e))?;
        let dir = self
            .paths
            .item_assets_dir(&captured.detail.id)
            .map_err(|e| sanitized_invalid_params(&e))?;
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|_| McpError::internal_error("failed to prepare asset directory", None))?;
        let safe_name: String = std::path::Path::new(&params.file_name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file.bin")
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        tokio::fs::write(dir.join(&safe_name), &bytes)
            .await
            .map_err(|_| McpError::internal_error("failed to store asset file", None))?;
        serialize_tool_json(&McpSaveResponse {
            id: &captured.detail.id,
            status: "created",
        })
    }
}

#[allow(clippy::unused_async_trait_impl)]
#[tool_handler]
impl ServerHandler for InklingMcpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions("Inkling local-first personal library MCP server.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_model() -> Arc<dyn Embedder> {
        Arc::new(inkling_ai::NomicEmbedder::new(std::path::Path::new(
            "missing",
        )))
    }
    use tempfile::tempdir;

    #[test]
    fn serializes_mcp_responses_directly_with_expected_camel_case_keys() {
        let search_json = serialize_tool_json(&McpSearchResponse {
            items: vec![McpCardSummary {
                id: "it-1",
                kind: "note",
                title: Some("Hello"),
                url: None,
                excerpt: Some("World"),
                saved_at: 1234,
            }],
        })
        .expect("serialize search");
        let parsed: Value = serde_json::from_str(&search_json).expect("parse");
        assert_eq!(parsed["items"][0]["id"], "it-1");
        assert_eq!(parsed["items"][0]["savedAt"], 1234);

        let spaces_json = serialize_tool_json(&McpSpacesResponse {
            spaces: vec![McpSpaceSummary {
                id: "sp-1",
                name: "Inbox",
                smart: true,
                item_count: Some(7),
            }],
        })
        .expect("serialize spaces");
        let parsed_spaces: Value = serde_json::from_str(&spaces_json).expect("parse spaces");
        assert_eq!(parsed_spaces["spaces"][0]["itemCount"], 7);
        assert_eq!(parsed_spaces["spaces"][0]["smart"], Value::Bool(true));
    }

    #[test]
    fn slices_item_body_without_allocating_and_borrows_card_summaries() {
        let text = "Hello 🦀 world 日本語";
        let (page0, off0, total0, next0) = slice_utf8_char_page(text, 0, 7);
        assert_eq!(page0, "Hello 🦀");
        assert_eq!(off0, 0);
        assert_eq!(total0, 17);
        assert_eq!(next0, Some(7));

        let (page1, off1, total1, next1) = slice_utf8_char_page(text, 14, 10);
        assert_eq!(page1, "日本語");
        assert_eq!(off1, 14);
        assert_eq!(total1, 17);
        assert_eq!(next1, None);

        let (past_end, off2, total2, next2) = slice_utf8_char_page(text, 100, 10);
        assert_eq!(past_end, "");
        assert_eq!(off2, 17);
        assert_eq!(total2, 17);
        assert_eq!(next2, None);
    }

    #[test]
    fn clamps_tool_limits_between_one_and_hundred() {
        assert_eq!(clamp_tool_limit(None), 20);
        assert_eq!(clamp_tool_limit(Some(0)), 1);
        assert_eq!(clamp_tool_limit(Some(1)), 1);
        assert_eq!(clamp_tool_limit(Some(45)), 45);
        assert_eq!(clamp_tool_limit(Some(500)), 100);
    }

    #[tokio::test]
    async fn search_returns_empty_for_whitespace_query_and_clamps_oversized_limit() {
        let dir = tempdir().expect("tempdir");
        let paths = Arc::new(LibraryPaths::new(dir.path().to_path_buf()));
        paths.ensure_dirs().expect("dirs");
        let db = Arc::new(LibraryDb::open_in_memory().await.expect("db"));
        db.set_setting(SETTING_AGENT_READ, "true")
            .await
            .expect("enable read");
        let _ = db
            .create_note(CreateNoteInput {
                title: Some("Rust Architecture".to_owned()),
                body: "MCP tool handlers with clamped limits".to_owned(),
                metadata: None,
                sample: Some(false),
            })
            .await
            .expect("note");

        let server = InklingMcpServer::new(Arc::clone(&db), paths, no_model());

        let blank = server
            .search(Parameters(SearchParams {
                query: "   \t\n ".to_owned(),
                limit: Some(0),
                kind: None,
            }))
            .await
            .expect("blank search");
        let blank_json: serde_json::Value = serde_json::from_str(&blank).expect("json");
        assert_eq!(
            blank_json["items"].as_array().expect("items array").len(),
            0
        );

        let found = server
            .search(Parameters(SearchParams {
                query: "Rust".to_owned(),
                limit: Some(999),
                kind: None,
            }))
            .await
            .expect("valid search");
        let found_json: serde_json::Value = serde_json::from_str(&found).expect("json");
        assert_eq!(
            found_json["items"].as_array().expect("items array").len(),
            1
        );
    }

    #[tokio::test]
    async fn enforces_agent_read_and_save_gates_independently_across_tools() {
        let dir = tempdir().expect("tempdir");
        let paths = Arc::new(LibraryPaths::new(dir.path().to_path_buf()));
        paths.ensure_dirs().expect("dirs");
        let db = Arc::new(LibraryDb::open_in_memory().await.expect("db"));
        let server = InklingMcpServer::new(Arc::clone(&db), paths, no_model());

        // Both gates are off by default.
        let read_err = server.list_spaces().await.expect_err("read denied");
        assert!(format!("{read_err:?}").contains("turned off in Settings"));
        let save_err = server
            .save_note(Parameters(SaveNoteParams {
                title: Some("Blocked".to_owned()),
                text: "must fail".to_owned(),
            }))
            .await
            .expect_err("save denied");
        assert!(format!("{save_err:?}").contains("turned off in Settings"));

        // Enable read only (including trimmed/case-insensitive setting values): reads work, saves stay blocked.
        db.set_setting(SETTING_AGENT_READ, " TRUE ")
            .await
            .expect("enable read");
        assert!(server.list_spaces().await.is_ok());
        assert!(
            server
                .list(Parameters(ListParams {
                    cursor: None,
                    limit: Some(10),
                }))
                .await
                .is_ok()
        );
        assert!(
            server
                .save_link(Parameters(SaveLinkParams {
                    url: "https://example.com".to_owned(),
                    title: None,
                }))
                .await
                .is_err()
        );
        assert!(
            server
                .save_quote(Parameters(SaveQuoteParams {
                    text: "Quote".to_owned(),
                    attribution: None,
                    url: None,
                }))
                .await
                .is_err()
        );

        // Flip to save only: saves succeed, reads are blocked.
        db.set_setting(SETTING_AGENT_READ, "false")
            .await
            .expect("disable read");
        db.set_setting(SETTING_AGENT_SAVE, "1")
            .await
            .expect("enable save");
        assert!(server.list_spaces().await.is_err());
        assert!(
            server
                .get_item(Parameters(GetItemParams {
                    id: "any".to_owned(),
                    text_offset: None,
                }))
                .await
                .is_err()
        );
        assert!(
            server
                .save_note(Parameters(SaveNoteParams {
                    title: Some("Allowed".to_owned()),
                    text: "saved cleanly".to_owned(),
                }))
                .await
                .is_ok()
        );
    }

    #[test]
    fn enforces_per_tool_input_byte_caps() {
        assert!(validate_tool_input_bytes("query", "rust", MAX_MCP_QUERY_BYTES).is_ok());
        assert!(
            validate_tool_input_bytes(
                "query",
                &"q".repeat(MAX_MCP_QUERY_BYTES),
                MAX_MCP_QUERY_BYTES
            )
            .is_ok()
        );
        assert!(
            validate_tool_input_bytes(
                "query",
                &"q".repeat(MAX_MCP_QUERY_BYTES + 1),
                MAX_MCP_QUERY_BYTES
            )
            .is_err()
        );
        assert!(
            validate_tool_input_bytes(
                "text",
                &"x".repeat(MAX_MCP_TEXT_BYTES + 1),
                MAX_MCP_TEXT_BYTES
            )
            .is_err()
        );
        assert!(
            validate_tool_input_bytes("id", &"i".repeat(MAX_MCP_ID_BYTES + 1), MAX_MCP_ID_BYTES)
                .is_err()
        );
    }

    #[test]
    fn sanitizes_internal_filesystem_paths_from_mcp_errors() {
        let unix_err = sanitize_mcp_error_message(
            "failed to open /Users/alice/Library/ApplicationSupport/Inkling/library.sqlite: permission denied",
        );
        assert!(!unix_err.contains("/Users/alice"));
        assert!(!unix_err.contains("library.sqlite"));
        assert!(unix_err.contains("<redacted-path>"));

        let linux_err = sanitize_mcp_error_message(
            "i/o error at '/home/bob/.local/share/inkling/assets/items/1/a.png'",
        );
        assert!(!linux_err.contains("/home/bob"));
        assert!(linux_err.contains("<redacted-path>"));

        let win_err = sanitize_mcp_error_message(
            r"cannot read C:\Users\bob\AppData\Roaming\Inkling\secret.bin",
        );
        assert!(!win_err.contains("AppData"));
        assert!(win_err.contains("<redacted-path>"));

        let unc_err = sanitize_mcp_error_message(r"denied \\fileserver\private\vault.db");
        assert!(!unc_err.contains("fileserver"));
        assert!(unc_err.contains("<redacted-path>"));

        // Normal user-facing validation errors without paths stay clear and intact.
        assert_eq!(
            sanitize_mcp_error_message("item not found"),
            "item not found"
        );
    }
}
