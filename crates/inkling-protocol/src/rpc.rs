use crate::error::{AgentError, LibraryError};
use crate::models::{
    AgentAccess, CardScope, ItemKind, LibraryChange, SpaceColor, SpaceKind, SpaceQuery,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Standard JSON-RPC 2.0 version tag.
pub const JSONRPC_VERSION: &str = "2.0";

/// Maximum items returned by a single agent search or list call.
pub const AGENT_PAGE_LIMIT: u32 = 50;

/// Maximum characters returned per text page for agent item reads.
pub const AGENT_TEXT_PAGE: u64 = 20_000;

/// Standard JSON-RPC 2.0 error codes plus inkling application codes.
pub mod error_codes {
    pub const PARSE_ERROR: i32 = -32700;
    pub const INVALID_REQUEST: i32 = -32600;
    pub const METHOD_NOT_FOUND: i32 = -32601;
    pub const INVALID_PARAMS: i32 = -32602;
    pub const INTERNAL_ERROR: i32 = -32603;
    pub const LIBRARY_ERROR: i32 = -32000;
    pub const AGENT_ERROR: i32 = -32001;
    pub const FORBIDDEN_WEB_METHOD: i32 = -32003;
}

/// JSON-RPC 2.0 request correlation identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RpcId {
    Number(u64),
    String(String),
}

/// Wire JSON-RPC 2.0 request frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpcRequest {
    pub jsonrpc: String,
    pub id: RpcId,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

impl RpcRequest {
    pub fn new(id: RpcId, method: impl Into<String>, params: Value) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_owned(),
            id,
            method: method.into(),
            params,
        }
    }
}

/// Wire JSON-RPC 2.0 error object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i32, message: impl Into<String>, data: Option<Value>) -> Self {
        Self {
            code,
            message: message.into(),
            data,
        }
    }

    pub fn from_library(error: &LibraryError) -> Self {
        Self {
            code: error_codes::LIBRARY_ERROR,
            message: error.message.clone(),
            data: serde_json::to_value(error).ok(),
        }
    }

    pub fn from_agent(error: &AgentError) -> Self {
        Self {
            code: error_codes::AGENT_ERROR,
            message: error.message.clone(),
            data: serde_json::to_value(error).ok(),
        }
    }
}

/// Wire JSON-RPC 2.0 response frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpcResponse {
    pub jsonrpc: String,
    pub id: RpcId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl RpcResponse {
    pub fn ok(id: RpcId, result: Value) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_owned(),
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: RpcId, error: RpcError) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_owned(),
            id,
            result: None,
            error: Some(error),
        }
    }
}

/// Server-to-client JSON-RPC 2.0 notification (e.g. `library.change`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RpcNotification {
    pub jsonrpc: String,
    pub method: String,
    pub params: Value,
}

impl RpcNotification {
    pub fn library_change(change: &LibraryChange) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_owned(),
            method: "changes".to_owned(),
            params: serde_json::to_value(change).unwrap_or(Value::Null),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ByIdParams {
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdsParams {
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardsParams {
    pub scope: CardScope,
    pub cursor: Option<String>,
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchParams {
    pub query: String,
    pub limit: u32,
    #[serde(default)]
    pub semantic: Option<bool>,
    #[serde(default)]
    pub instant: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SimilarityBy {
    Text,
    Image,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimilarParams {
    pub id: String,
    pub by: SimilarityBy,
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShuffleParams {
    #[serde(default)]
    pub space_id: Option<String>,
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateNoteInput {
    #[serde(default)]
    pub title: Option<String>,
    pub body: String,
    #[serde(default)]
    pub metadata: Option<Map<String, Value>>,
    #[serde(default)]
    pub sample: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateQuoteInput {
    pub body: String,
    #[serde(default)]
    pub attribution: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub metadata: Option<Map<String, Value>>,
    #[serde(default)]
    pub sample: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureUrlInput {
    pub source_url: String,
    #[serde(default)]
    pub capture_source: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFileInput {
    pub file_name: String,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(with = "crate::models::serde_bytes_b64")]
    pub bytes: Vec<u8>,
    #[serde(default)]
    pub sample: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateItemInput {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub body_format: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub source_label: Option<String>,
    #[serde(default)]
    pub local_asset_path: Option<String>,
    #[serde(default)]
    pub thumbnail_path: Option<String>,
    #[serde(default)]
    pub metadata: Option<Map<String, Value>>,
    #[serde(default)]
    pub metadata_patch: Option<Map<String, Value>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetArchivedParams {
    pub id: String,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetArchivedManyParams {
    pub ids: Vec<String>,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateSpaceInput {
    pub name: String,
    #[serde(default)]
    pub color: Option<SpaceColor>,
    #[serde(default)]
    pub query: Option<SpaceQuery>,
    #[serde(default)]
    pub kind: Option<SpaceKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSpaceInput {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub color: Option<SpaceColor>,
    #[serde(default)]
    pub query: Option<SpaceQuery>,
    #[serde(default)]
    pub position: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwapSpacesParams {
    pub first_id: String,
    pub second_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceItemParams {
    pub space_id: String,
    pub item_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceItemsParams {
    pub space_id: String,
    pub item_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemIdParams {
    pub item_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemIdsParams {
    pub item_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobIdParams {
    pub job_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportLibraryParams {
    pub destination: String,
    pub timezone_offset_minutes: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportLibraryParams {
    pub export_directory: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedLink {
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub saved_at: Option<i64>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub folder: Option<Vec<String>>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportLinksInput {
    pub from: String,
    pub links: Vec<ImportedLink>,
    #[serde(default)]
    pub dry_run: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoLinkImportParams {
    pub batch: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySizeParams {
    pub refresh: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetEnabledParams {
    pub enabled: bool,
}

/// Complete typed enumeration of every library RPC method.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "camelCase")]
pub enum LibraryMethod {
    Status,
    KindCounts,
    Cards(CardsParams),
    CardsById(IdsParams),
    Item(ByIdParams),
    ItemContent(ByIdParams),
    ArticleHtml(ByIdParams),
    Search(SearchParams),
    Similar(SimilarParams),
    Shuffle(ShuffleParams),
    CreateNote(CreateNoteInput),
    CreateQuote(CreateQuoteInput),
    CaptureUrl(CaptureUrlInput),
    SaveFile(SaveFileInput),
    SaveScreenshot(SaveFileInput),
    UpdateItem(Box<UpdateItemInput>),
    SetArchived(SetArchivedParams),
    SetArchivedMany(SetArchivedManyParams),
    DeleteItem(ByIdParams),
    DeleteArchived,
    SampleCount,
    RemoveSamples,
    Spaces,
    CreateSpace(CreateSpaceInput),
    UpdateSpace(UpdateSpaceInput),
    DeleteSpace(ByIdParams),
    RestoreSpace(ByIdParams),
    SwapSpaces(SwapSpacesParams),
    AddToSpace(SpaceItemParams),
    RemoveFromSpace(SpaceItemParams),
    AddManyToSpace(SpaceItemsParams),
    RemoveManyFromSpace(SpaceItemsParams),
    ItemSpaces(ItemIdParams),
    ItemSpaceExclusions(ItemIdParams),
    JobsFor(ItemIdsParams),
    ActiveJobs,
    WaitForIdleJobs,
    RetryJob(JobIdParams),
    RunOcr(ItemIdParams),
    ExportLibrary(ExportLibraryParams),
    ImportLibrary(ImportLibraryParams),
    ImportLinks(ImportLinksInput),
    UndoLinkImport(UndoLinkImportParams),
    LastLinkImport,
    LastExport,
    LibrarySize(LibrarySizeParams),
    OnboardingCompleted,
    CompleteOnboarding,
    WebAccess,
    SetWebAccess(SetEnabledParams),
    ResetWebAccess,
    AgentAccess,
    SetAgentAccess(AgentAccess),
}

impl LibraryMethod {
    /// Returns true if this method is restricted to desktop clients and forbidden
    /// for remote/paired web browser clients.
    pub const fn is_desktop_only(&self) -> bool {
        matches!(
            self,
            Self::SaveScreenshot(_)
                | Self::WaitForIdleJobs
                | Self::ExportLibrary(_)
                | Self::ImportLibrary(_)
                | Self::WebAccess
                | Self::SetWebAccess(_)
                | Self::ResetWebAccess
                | Self::AgentAccess
                | Self::SetAgentAccess(_)
        )
    }

    /// Parses a JSON-RPC 2.0 request into a strongly typed `LibraryMethod`.
    pub fn decode(method: &str, params: &Value) -> Result<Self, RpcError> {
        let is_empty_params =
            params.is_null() || params.as_object().is_some_and(serde_json::Map::is_empty);
        let envelope = if is_empty_params {
            serde_json::json!({ "method": method })
        } else {
            serde_json::json!({ "method": method, "params": params })
        };
        serde_json::from_value(envelope).map_err(|err| {
            RpcError::new(
                error_codes::INVALID_PARAMS,
                format!("invalid parameters for `{method}`: {err}"),
                None,
            )
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentFilters {
    #[serde(default)]
    pub kind: Option<ItemKind>,
    #[serde(default)]
    pub space_id: Option<String>,
    #[serde(default)]
    pub since: Option<i64>,
    #[serde(default)]
    pub until: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSearchParams {
    pub query: String,
    #[serde(default)]
    pub limit: Option<u32>,
    #[serde(flatten)]
    pub filters: AgentFilters,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentListParams {
    #[serde(default)]
    pub cursor: Option<String>,
    #[serde(default)]
    pub limit: Option<u32>,
    #[serde(flatten)]
    pub filters: AgentFilters,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentItemParams {
    pub id: String,
    #[serde(default)]
    pub text_offset: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSaveLinkParams {
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSaveNoteParams {
    pub text: String,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSaveQuoteParams {
    pub text: String,
    #[serde(default)]
    pub attribution: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSaveFileParams {
    pub file_name: String,
    #[serde(with = "crate::models::serde_bytes_b64")]
    pub bytes: Vec<u8>,
}

/// Complete typed enumeration of every restricted AI/CLI agent RPC method.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "camelCase")]
pub enum AgentMethod {
    AgentSearch(AgentSearchParams),
    AgentList(AgentListParams),
    AgentItem(AgentItemParams),
    AgentImage(ByIdParams),
    AgentFile(ByIdParams),
    AgentSpaces,
    AgentSaveLink(AgentSaveLinkParams),
    AgentSaveNote(AgentSaveNoteParams),
    AgentSaveQuote(AgentSaveQuoteParams),
    AgentSaveFile(AgentSaveFileParams),
}

impl AgentMethod {
    pub const fn requires_save_permission(&self) -> bool {
        matches!(
            self,
            Self::AgentSaveLink(_)
                | Self::AgentSaveNote(_)
                | Self::AgentSaveQuote(_)
                | Self::AgentSaveFile(_)
        )
    }

    pub fn decode(method: &str, params: &Value) -> Result<Self, RpcError> {
        let is_empty_params =
            params.is_null() || params.as_object().is_some_and(serde_json::Map::is_empty);
        let envelope = if is_empty_params {
            serde_json::json!({ "method": method })
        } else {
            serde_json::json!({ "method": method, "params": params })
        };
        serde_json::from_value(envelope).map_err(|err| {
            RpcError::new(
                error_codes::INVALID_PARAMS,
                format!("invalid parameters for `{method}`: {err}"),
                None,
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_only_boundary_matches_contract() {
        assert!(LibraryMethod::WaitForIdleJobs.is_desktop_only());
        assert!(LibraryMethod::WebAccess.is_desktop_only());
        assert!(LibraryMethod::ResetWebAccess.is_desktop_only());
        assert!(LibraryMethod::AgentAccess.is_desktop_only());
        assert!(
            LibraryMethod::ExportLibrary(ExportLibraryParams {
                destination: "/tmp".to_owned(),
                timezone_offset_minutes: 0,
            })
            .is_desktop_only()
        );
        assert!(!LibraryMethod::Status.is_desktop_only());
        assert!(
            !LibraryMethod::Search(SearchParams {
                query: "rust".to_owned(),
                limit: 20,
                semantic: Some(true),
                instant: Some(false),
            })
            .is_desktop_only()
        );
    }

    #[test]
    fn decode_unit_and_payload_library_methods() {
        assert_eq!(
            LibraryMethod::decode("status", &Value::Null).expect("decode status"),
            LibraryMethod::Status
        );
        let decoded = LibraryMethod::decode(
            "cards",
            &serde_json::json!({
                "scope": { "_tag": "Space", "spaceId": "s1" },
                "cursor": null,
                "limit": 40
            }),
        )
        .expect("decode cards");
        assert_eq!(
            decoded,
            LibraryMethod::Cards(CardsParams {
                scope: CardScope::Space {
                    space_id: "s1".to_owned()
                },
                cursor: None,
                limit: 40,
            })
        );
    }

    #[test]
    fn agent_permissions_distinguish_read_and_save() {
        assert!(!AgentMethod::AgentSpaces.requires_save_permission());
        assert!(
            AgentMethod::AgentSaveNote(AgentSaveNoteParams {
                text: "hi".to_owned(),
                title: None,
            })
            .requires_save_permission()
        );
    }

    #[test]
    fn jsonrpc_response_round_trip() {
        let resp = RpcResponse::ok(RpcId::Number(7), serde_json::json!({ "ok": true }));
        let raw = serde_json::to_string(&resp).expect("serialize");
        let back: RpcResponse = serde_json::from_str(&raw).expect("deserialize");
        assert_eq!(back, resp);
    }
}
