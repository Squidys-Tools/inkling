//! Typed domain models, capture payloads, error types, JSON-RPC 2.0 protocol,
//! and authenticated binary framing shared across inkling services and clients.

pub mod capture;
pub mod error;
pub mod models;
pub mod rpc;
pub mod wire;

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
pub use wire::{
    HANDSHAKE_TIMEOUT, MAX_FRAME_BYTES, MAX_HANDSHAKE_BYTES, PeerRole, ServerIdentity, WireError,
    accept_handshake, constant_time_eq, initiate_handshake, read_frame, write_frame,
};
