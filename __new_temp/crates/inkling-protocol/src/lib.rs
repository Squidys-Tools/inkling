//! Typed domain models, capture payloads, error types, and JSON-RPC 2.0 protocol
//! shared across all inkling Rust services and TypeScript clients.

pub mod capture;
pub mod error;
pub mod models;
pub mod rpc;

pub use capture::{
    CAPTURE_COMPANION_PORT, CAPTURE_RECEIVER_PORTS, CaptureIntent, CaptureIntentPayloadV1,
    CaptureIntentV1, CapturePayloadV1, ImageCapturePayloadV1, PageCapturePayloadV1,
    QuoteCapturePayloadV1, TextNoteCapturePayloadV1, cut_attribution, cut_quote, cut_title,
};
pub use error::{AgentError, AgentErrorReason, LibraryError, UNSUPPORTED_IMAGE_ERROR};
pub use models::{
    AgentAccess, AgentFile, AgentItem, AgentItemFile, AgentItemSummary, AgentSaved,
    AgentSavedStatus, AgentSpace, CapturedItem, CardMetadata, CardPage, CardScope, ExportReport,
    ImportReport, ItemContent, ItemDetail, ItemKind, ItemRecord, Job, JobStatus, KindCount,
    LastExport, LastLinkImport, LibraryCard, LibraryChange, LibraryStatus, LinkImportReport,
    LinkImportUndo, Space, SpaceColor, SpaceKind, SpaceQuery, WebAccess,
};
pub use rpc::{
    AGENT_PAGE_LIMIT, AGENT_TEXT_PAGE, AgentFilters, AgentMethod, JSONRPC_VERSION, LibraryMethod,
    RpcError, RpcId, RpcNotification, RpcRequest, RpcResponse, SimilarityBy,
};
