//! Typed domain models, capture payloads, error types, JSON-RPC 2.0 protocol,
//! and authenticated binary framing shared across inkling services and clients.

pub mod capture;
pub mod error;
pub mod models;
pub mod rpc;
#[cfg(not(target_arch = "wasm32"))]
pub mod wire;

pub use capture::{
    CAPTURE_RECEIVER_PORTS, CaptureIntent, CaptureIntentPayloadV1, CaptureIntentV1,
    CapturePayloadV1, ImageCapturePayloadV1, PageCapturePayloadV1, QuoteCapturePayloadV1,
    TextNoteCapturePayloadV1, cut_attribution, cut_quote, cut_title,
};
pub use error::{AgentError, AgentErrorReason, LibraryError, UNSUPPORTED_IMAGE_ERROR};
pub use models::{
    AgentAccess, AgentFile, AgentItem, AgentItemFile, AgentItemSummary, AgentSaved,
    AgentSavedStatus, AgentSpace, CapturedItem, CardMetadata, CardPage, CardScope, ExportReport,
    ImportReport, ImportedFrom, ItemContent, ItemDetail, ItemKind, ItemRecord, Job, JobStatus,
    KindCount, LastExport, LastLinkImport, LibraryCard, LibraryChange, LibraryStatus,
    LinkImportReport, LinkImportUndo, Space, SpaceColor, SpaceKind, SpaceQuery, WebAccess,
    job_kind,
};
pub use rpc::{
    AGENT_PAGE_LIMIT, AGENT_TEXT_PAGE, AgentFilters, AgentMethod, JSONRPC_VERSION, LibraryMethod,
    RpcError, RpcId, RpcNotification, RpcRequest, RpcResponse, SimilarityBy,
};
#[cfg(not(target_arch = "wasm32"))]
pub use wire::{
    HANDSHAKE_TIMEOUT, MAX_FRAME_BYTES, MAX_HANDSHAKE_BYTES, PeerRole, ServerIdentity, WireError,
    accept_handshake, constant_time_eq, initiate_handshake, read_frame, write_frame,
};

/// Parses an [`ItemKind`] string safely, falling back to [`ItemKind::File`] for unknown values.
pub fn parse_item_kind_or_default(raw: &str) -> ItemKind {
    ItemKind::parse_or_default(raw)
}

/// Parses a [`SpaceColor`] string safely, falling back to [`SpaceColor::Blue`] for unknown values.
pub fn parse_space_color_or_default(raw: &str) -> SpaceColor {
    SpaceColor::parse_or_default(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_and_unknown_item_kinds_with_safe_fallback() {
        assert_eq!(parse_item_kind_or_default("Article"), ItemKind::Article);
        assert_eq!(parse_item_kind_or_default("  pdf  "), ItemKind::Pdf);
        assert_eq!(parse_item_kind_or_default("nOtE"), ItemKind::Note);
        assert_eq!(parse_item_kind_or_default(""), ItemKind::File);
        assert_eq!(parse_item_kind_or_default("unknown-kind"), ItemKind::File);
        assert_eq!(ItemKind::parse("unknown-kind"), None);
    }

    #[test]
    fn parses_known_and_unknown_space_colors_with_safe_fallback() {
        for color in SpaceColor::ALL {
            assert_eq!(SpaceColor::parse(color.as_str()), Some(color));
            assert_eq!(parse_space_color_or_default(color.as_str()), color);
        }
        assert_eq!(parse_space_color_or_default("  GREEN "), SpaceColor::Green);
        assert_eq!(parse_space_color_or_default(""), SpaceColor::Blue);
        assert_eq!(parse_space_color_or_default("magenta"), SpaceColor::Blue);
        assert_eq!(SpaceColor::parse("magenta"), None);
    }
}
