use super::narrow::Filter;
use super::sanitize::{
    MAX_MCP_BASE64_BYTES, MAX_MCP_ID_BYTES, MAX_MCP_QUERY_BYTES, MAX_MCP_TEXT_BYTES,
    MAX_MCP_TITLE_BYTES, MAX_MCP_URL_BYTES, McpBinaryAssetResponse, McpItemResponse,
    McpListResponse, McpSaveResponse, McpSearchResponse, McpSpaceSummary, McpSpacesResponse,
    build_card_summaries, clamp_tool_limit, sanitized_internal_error, sanitized_invalid_params,
    serialize_tool_json, slice_utf8_char_page, validate_tool_input_bytes,
};
use crate::params::{
    GetItemParams, IdOnlyParams, ListParams, Narrow, SaveFileParams, SaveLinkParams,
    SaveNoteParams, SaveQuoteParams, SearchParams,
};
use base64::Engine as _;
use inkling_ai::Embedder;
use inkling_core::{LibraryPaths, parse_safe_http_url};
use inkling_db::LibraryDb;
use inkling_jobs::files::{FileError, NewFile, save_file};
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput};
use inkling_protocol::{AGENT_TEXT_PAGE, ItemRecord, LibraryCard, SpaceKind};
use inkling_search::{SearchOptions, search_library};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{ServerCapabilities, ServerConfig};
use rmcp::{ErrorData as McpError, ServerHandler, tool, tool_handler, tool_router};
use std::path::PathBuf;
use std::sync::Arc;

pub(super) const SETTING_AGENT_READ: &str = "agent_access_read";
pub(super) const SETTING_AGENT_SAVE: &str = "agent_access_save";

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

    /// The best matches for `query` that `narrow` keeps.
    ///
    /// # Errors
    /// Returns an error when reading is off, a filter is not understood, or the search fails.
    pub async fn matching(
        &self,
        query: &str,
        narrow: &Narrow,
        limit: Option<u32>,
    ) -> Result<Vec<LibraryCard>, McpError> {
        self.require_read().await?;
        validate_tool_input_bytes("query", query, MAX_MCP_QUERY_BYTES)?;
        let filter = Filter::read(&self.db, &self.embedder, narrow).await?;
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let limit = clamp_tool_limit(limit);
        // Filtering comes after ranking, so a narrowed search ranks as many as it can.
        let options = SearchOptions {
            limit: if filter.is_open() { limit } else { 200 },
            semantic: true,
            instant: false,
        };
        let mut cards = search_library(&self.db, Some(&self.embedder), query, &options)
            .await
            .map_err(|e| sanitized_internal_error(&e))?;
        cards.retain(|card| filter.keeps(card));
        cards.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        Ok(cards)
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

    /// Fails unless Settings lets tools read the library.
    pub async fn require_read(&self) -> Result<(), McpError> {
        if !self.is_setting_enabled(SETTING_AGENT_READ).await? {
            return Err(McpError::invalid_request(
                "agent read access is turned off. Turn on \"Allow AI agents to read library\" in inkling's Settings, under AI & MCP",
                None,
            ));
        }
        Ok(())
    }

    /// The item with `id`, unless there is none or it is in the Trash.
    async fn visible_item(&self, id: &str) -> Result<ItemRecord, McpError> {
        self.db
            .get_item(id)
            .await
            .map_err(|e| sanitized_internal_error(&e))?
            .filter(|item| !item.detail.archived)
            .ok_or_else(|| McpError::invalid_params("item not found", None))
    }

    /// Where an item's saved file is, for a caller allowed to read the library.
    pub async fn item_file(&self, id: &str) -> Result<PathBuf, McpError> {
        self.require_read().await?;
        validate_tool_input_bytes("id", id, MAX_MCP_ID_BYTES)?;
        let Some(rel) = self.visible_item(id).await?.detail.local_asset_path else {
            return Err(McpError::invalid_params(
                "item has no local asset file",
                None,
            ));
        };
        self.paths
            .resolve_existing_asset(&rel)
            .map_err(|e| sanitized_invalid_params(&e))
    }

    /// Fails unless Settings lets tools save to the library.
    pub async fn require_save(&self) -> Result<(), McpError> {
        if !self.is_setting_enabled(SETTING_AGENT_SAVE).await? {
            return Err(McpError::invalid_request(
                "agent save access is turned off. Turn on \"Allow AI agents to save items\" in inkling's Settings, under AI & MCP",
                None,
            ));
        }
        Ok(())
    }
}

#[tool_router]
impl InklingMcpServer {
    #[tool(description = "Search the user's Inkling library by text or color")]
    pub(super) async fn search(
        &self,
        Parameters(params): Parameters<SearchParams>,
    ) -> Result<String, McpError> {
        let cards = self
            .matching(&params.query, &params.narrow, params.limit)
            .await?;
        let items = build_card_summaries(&cards, None);
        serialize_tool_json(&McpSearchResponse { items })
    }

    #[tool(description = "List recent items in the Inkling library (newest first)")]
    pub async fn list(
        &self,
        Parameters(params): Parameters<ListParams>,
    ) -> Result<String, McpError> {
        self.require_read().await?;
        if let Some(ref cursor) = params.cursor {
            validate_tool_input_bytes("cursor", cursor, MAX_MCP_ID_BYTES)?;
        }
        let limit = clamp_tool_limit(params.limit);
        let filter = Filter::read(&self.db, &self.embedder, &params.narrow).await?;
        let page = filter
            .page(&self.db, params.cursor.as_deref(), limit)
            .await?;
        let items = build_card_summaries(&page.cards, None);
        serialize_tool_json(&McpListResponse {
            items,
            next: page.next.as_deref(),
        })
    }

    #[tool(description = "Read a full item record and a bounded page of its text")]
    pub async fn get_item(
        &self,
        Parameters(params): Parameters<GetItemParams>,
    ) -> Result<String, McpError> {
        self.require_read().await?;
        validate_tool_input_bytes("id", &params.id, MAX_MCP_ID_BYTES)?;
        let item = self.visible_item(&params.id).await?;
        let spaces = self
            .db
            .item_spaces(&params.id)
            .await
            .map_err(|e| sanitized_internal_error(&e))?;
        let page_size = usize::try_from(AGENT_TEXT_PAGE).unwrap_or(20_000);
        let (slice, offset, total_chars, next_offset) = slice_utf8_char_page(
            item.detail.readable_text(),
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
        let item = self.visible_item(&params.id).await?;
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
        let item = self.visible_item(&params.id).await?;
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
    pub(super) async fn list_spaces(&self) -> Result<String, McpError> {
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
    pub(super) async fn save_link(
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
    pub(super) async fn save_note(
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
    pub(super) async fn save_quote(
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
    pub(super) async fn save_file(
        &self,
        Parameters(params): Parameters<SaveFileParams>,
    ) -> Result<String, McpError> {
        self.require_save().await?;
        validate_tool_input_bytes("file_name", &params.file_name, MAX_MCP_TITLE_BYTES)?;
        validate_tool_input_bytes("base64_bytes", &params.base64_bytes, MAX_MCP_BASE64_BYTES)?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(params.base64_bytes.as_bytes())
            .map_err(|e| McpError::invalid_params(format!("invalid base64: {e}"), None))?;
        let captured = save_file(
            &self.db,
            &self.paths,
            NewFile {
                name: &params.file_name,
                bytes: &bytes,
                ..Default::default()
            },
        )
        .await
        .map_err(|error| match error {
            FileError::Empty | FileError::TooLarge => sanitized_invalid_params(&error),
            other => sanitized_internal_error(&other),
        })?;
        serialize_tool_json(&McpSaveResponse {
            id: &captured.detail.id,
            status: if captured.existing {
                "existing"
            } else {
                "created"
            },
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
