//! Conversions between `inkling_protocol` domain models and `dev.getinkling.v1.*` Protobuf messages.

use crate::state::AppState;
use axum::http::header::{AUTHORIZATION, HeaderName};
use buffa::EnumValue;
use buffa::MessageField;
use connectrpc::{ConnectError, ErrorCode, RequestContext};
use inkling_db::DbError;
use inkling_jobs::files::FileError;
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_protocol::{
    CardMetadata, CardScope, ItemDetail, ItemKind, Job, JobStatus, KindCount, LibraryCard,
    LibraryChange, LibraryError, SimilarityBy, Space, SpaceColor, SpaceKind, SpaceQuery, WebAccess,
    constant_time_eq,
};
use inkling_search::SearchError;
use inkling_sync::SyncError;

static CLIENT_HEADER: HeaderName = HeaderName::from_static("x-inkling-client");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientScope {
    Desktop,
    Web,
}

fn extract_bearer_token(ctx: &RequestContext) -> Option<&str> {
    ctx.headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(crate::auth::extract_bearer_token)
}

fn client_scope_from_headers(ctx: &RequestContext) -> ClientScope {
    if ctx
        .headers()
        .get(&CLIENT_HEADER)
        .and_then(|v| v.to_str().ok())
        == Some("desktop")
    {
        ClientScope::Desktop
    } else {
        ClientScope::Web
    }
}

pub fn authorize(expected_token: &str, ctx: &RequestContext) -> Result<ClientScope, ConnectError> {
    match extract_bearer_token(ctx) {
        Some(tok) if constant_time_eq(tok, expected_token) => Ok(client_scope_from_headers(ctx)),
        _ => Err(ConnectError::new(
            ErrorCode::Unauthenticated,
            "unauthorized",
        )),
    }
}

/// Authorizes an incoming `ConnectRPC` request directly against [`AppState`] without
/// cloning the active pairing token string on every RPC call.
pub fn authorize_state(
    state: &AppState,
    ctx: &RequestContext,
) -> Result<ClientScope, ConnectError> {
    match extract_bearer_token(ctx) {
        Some(tok) if state.verify_pairing_token(tok) => Ok(client_scope_from_headers(ctx)),
        _ => Err(ConnectError::new(
            ErrorCode::Unauthenticated,
            "unauthorized",
        )),
    }
}

/// Authorizes a save: the window's token, or the one a connected browser extension holds.
/// Only `CaptureService` accepts the second.
pub fn authorize_capture(state: &AppState, ctx: &RequestContext) -> Result<(), ConnectError> {
    match extract_bearer_token(ctx) {
        Some(tok) if state.verify_pairing_token(tok) || state.extension.verify(tok) => Ok(()),
        _ => Err(ConnectError::new(
            ErrorCode::Unauthenticated,
            "unauthorized",
        )),
    }
}

pub fn require_desktop(scope: ClientScope, rpc: &str) -> Result<(), ConnectError> {
    if scope == ClientScope::Desktop {
        Ok(())
    } else {
        Err(ConnectError::new(
            ErrorCode::PermissionDenied,
            format!("{rpc} is restricted to desktop clients"),
        ))
    }
}

pub fn db_err(err: DbError) -> ConnectError {
    match err {
        DbError::NotFound(msg) => ConnectError::new(ErrorCode::NotFound, msg),
        DbError::InvalidArgument(msg) => ConnectError::new(ErrorCode::InvalidArgument, msg),
        other => ConnectError::new(ErrorCode::Internal, other.to_string()),
    }
}

/// The renderer shows these as they are, so a folder that cannot be restored says why.
pub fn sync_err(err: SyncError) -> ConnectError {
    match err {
        SyncError::Db(err) => db_err(err),
        SyncError::InvalidArchive(msg) => ConnectError::new(ErrorCode::InvalidArgument, msg),
        err @ (SyncError::UnsafePath(_) | SyncError::ImportLimitExceeded(_)) => {
            ConnectError::new(ErrorCode::InvalidArgument, err.to_string())
        }
        other => ConnectError::new(ErrorCode::Internal, other.to_string()),
    }
}

pub fn search_err(err: SearchError) -> ConnectError {
    match err {
        SearchError::Db(err) => db_err(err),
        SearchError::Ai(err) => ConnectError::new(ErrorCode::Internal, err.to_string()),
    }
}

pub fn lib_err(err: LibraryError) -> ConnectError {
    ConnectError::new(ErrorCode::FailedPrecondition, err.message)
}

pub const fn pb_item_kind(kind: ItemKind) -> EnumValue<pb::ItemKind> {
    EnumValue::Known(match kind {
        ItemKind::Article => pb::ItemKind::ITEM_KIND_ARTICLE,
        ItemKind::Image => pb::ItemKind::ITEM_KIND_IMAGE,
        ItemKind::Note => pb::ItemKind::ITEM_KIND_NOTE,
        ItemKind::Pdf => pb::ItemKind::ITEM_KIND_PDF,
        ItemKind::Quote => pb::ItemKind::ITEM_KIND_QUOTE,
        ItemKind::Video => pb::ItemKind::ITEM_KIND_VIDEO,
        ItemKind::Post => pb::ItemKind::ITEM_KIND_POST,
        ItemKind::Book => pb::ItemKind::ITEM_KIND_BOOK,
        ItemKind::File => pb::ItemKind::ITEM_KIND_FILE,
    })
}

const fn is_card_metadata_empty(meta: &CardMetadata) -> bool {
    meta.social.is_none()
        && meta.image_urls.is_none()
        && meta.image_dimensions.is_none()
        && meta.lead_image_path.is_none()
        && meta.media_width.is_none()
        && meta.media_height.is_none()
        && meta.media_aspect_ratio.is_none()
        && meta.pdf_page_count.is_none()
        && meta.duration_seconds.is_none()
        && meta.file_size_bytes.is_none()
        && meta.reading_minutes.is_none()
        && meta.author.is_none()
        && meta.book.is_none()
        && meta.sample.is_none()
}

pub fn pb_card(card: LibraryCard) -> pb::LibraryCard {
    let metadata_json = if is_card_metadata_empty(&card.metadata) {
        "{}".to_owned()
    } else {
        serde_json::to_string(&card.metadata).unwrap_or_else(|_| "{}".to_owned())
    };
    pb::LibraryCard {
        id: card.id,
        kind: card.kind,
        title: card.title,
        description: card.description,
        source_url: card.source_url,
        source_label: card.source_label,
        local_asset_path: card.local_asset_path,
        thumbnail_path: card.thumbnail_path,
        palette: card.palette.unwrap_or_default(),
        ocr_text: card.ocr_text,
        created_at: card.created_at,
        archived: card.archived,
        has_article_content: card.has_article_content,
        updated_at: card.updated_at,
        metadata_json,
        ..Default::default()
    }
}

pub fn pb_item_detail(
    detail: ItemDetail,
    has_article_content: bool,
    existing: bool,
) -> pb::ItemDetail {
    let metadata_json = if detail.metadata.is_empty() {
        "{}".to_owned()
    } else {
        serde_json::to_string(&detail.metadata).unwrap_or_else(|_| "{}".to_owned())
    };
    pb::ItemDetail {
        id: detail.id,
        kind: detail.kind,
        title: detail.title,
        description: detail.description,
        source_url: detail.source_url,
        source_label: detail.source_label,
        local_asset_path: detail.local_asset_path,
        thumbnail_path: detail.thumbnail_path,
        palette: detail.palette.unwrap_or_default(),
        ocr_text: detail.ocr_text,
        created_at: detail.created_at,
        archived: detail.archived,
        body: detail.body,
        body_format: detail.body_format,
        note: detail.note,
        metadata_json,
        updated_at: detail.updated_at,
        has_article_content,
        existing,
        ..Default::default()
    }
}

pub fn pb_space(space: Space) -> pb::Space {
    let color = EnumValue::Known(match space.color {
        SpaceColor::Blue => pb::SpaceColor::SPACE_COLOR_BLUE,
        SpaceColor::Orange => pb::SpaceColor::SPACE_COLOR_ORANGE,
        SpaceColor::Green => pb::SpaceColor::SPACE_COLOR_GREEN,
        SpaceColor::Pink => pb::SpaceColor::SPACE_COLOR_PINK,
        SpaceColor::Purple => pb::SpaceColor::SPACE_COLOR_PURPLE,
        SpaceColor::Yellow => pb::SpaceColor::SPACE_COLOR_YELLOW,
    });
    let kind = EnumValue::Known(match space.kind {
        SpaceKind::Smart => pb::SpaceKind::SPACE_KIND_SMART,
        SpaceKind::Regular => pb::SpaceKind::SPACE_KIND_REGULAR,
    });
    pb::Space {
        id: space.id,
        name: space.name,
        color,
        query: MessageField::some(pb::SpaceQuery {
            text: space.query.text,
            kind: space.query.kind,
            ..Default::default()
        }),
        kind,
        position: space.position,
        created_at: space.created_at,
        updated_at: space.updated_at,
        item_count: space.item_count,
        ..Default::default()
    }
}

pub fn from_pb_space_color(color: EnumValue<pb::SpaceColor>) -> Option<SpaceColor> {
    match color.as_known()? {
        pb::SpaceColor::SPACE_COLOR_BLUE => Some(SpaceColor::Blue),
        pb::SpaceColor::SPACE_COLOR_ORANGE => Some(SpaceColor::Orange),
        pb::SpaceColor::SPACE_COLOR_GREEN => Some(SpaceColor::Green),
        pb::SpaceColor::SPACE_COLOR_PINK => Some(SpaceColor::Pink),
        pb::SpaceColor::SPACE_COLOR_PURPLE => Some(SpaceColor::Purple),
        pb::SpaceColor::SPACE_COLOR_YELLOW => Some(SpaceColor::Yellow),
        pb::SpaceColor::SPACE_COLOR_UNSPECIFIED => None,
    }
}

pub fn from_pb_space_kind(kind: EnumValue<pb::SpaceKind>) -> Option<SpaceKind> {
    match kind.as_known()? {
        pb::SpaceKind::SPACE_KIND_SMART => Some(SpaceKind::Smart),
        pb::SpaceKind::SPACE_KIND_REGULAR => Some(SpaceKind::Regular),
        pb::SpaceKind::SPACE_KIND_UNSPECIFIED => None,
    }
}

/// Converts a vector of spaces into protobuf representations with exact preallocated capacity.
pub fn pb_spaces(spaces: Vec<Space>) -> Vec<pb::Space> {
    let mut out = Vec::with_capacity(spaces.len());
    for space in spaces {
        out.push(pb_space(space));
    }
    out
}

pub fn from_pb_space_query(query: Option<&pb::SpaceQuery>) -> Option<SpaceQuery> {
    let q = query?;
    Some(SpaceQuery {
        text: q.text.clone(),
        kind: q.kind.clone(),
    })
}

/// Converts an owned protobuf `SpaceQuery` without cloning its `text` or `kind` fields.
pub fn from_pb_space_query_owned(query: Option<pb::SpaceQuery>) -> Option<SpaceQuery> {
    let q = query?;
    Some(SpaceQuery {
        text: q.text,
        kind: q.kind,
    })
}

pub fn from_pb_card_scope(scope: Option<&pb::CardScope>) -> CardScope {
    match scope.and_then(|s| s.scope.as_ref()) {
        Some(pb::card_scope::Scope::Archived(true)) => CardScope::Archived {},
        Some(pb::card_scope::Scope::SpaceId(id)) => CardScope::Space {
            space_id: id.clone(),
        },
        _ => CardScope::Active {},
    }
}

/// Converts an owned protobuf `CardScope` without cloning `space_id`.
pub fn from_pb_card_scope_owned(scope: Option<pb::CardScope>) -> CardScope {
    match scope.and_then(|s| s.scope) {
        Some(pb::card_scope::Scope::Archived(true)) => CardScope::Archived {},
        Some(pb::card_scope::Scope::SpaceId(space_id)) => CardScope::Space { space_id },
        _ => CardScope::Active {},
    }
}

pub fn from_pb_similarity_by(by: EnumValue<pb::SimilarityBy>) -> SimilarityBy {
    match by.as_known() {
        Some(pb::SimilarityBy::SIMILARITY_BY_IMAGE) => SimilarityBy::Image,
        _ => SimilarityBy::Text,
    }
}

/// A refused file is the caller's to fix; anything else is ours.
pub fn file_err(error: FileError) -> ConnectError {
    match error {
        FileError::Db(error) => db_err(error),
        refused @ (FileError::Empty | FileError::TooLarge) => {
            ConnectError::new(ErrorCode::InvalidArgument, refused.to_string())
        }
        other => ConnectError::new(ErrorCode::Internal, other.to_string()),
    }
}

pub fn pb_job(job: Job) -> pb::Job {
    let status = EnumValue::Known(match job.status {
        JobStatus::Pending => pb::JobStatus::JOB_STATUS_PENDING,
        JobStatus::Processing => pb::JobStatus::JOB_STATUS_PROCESSING,
        JobStatus::Completed => pb::JobStatus::JOB_STATUS_COMPLETED,
        JobStatus::Failed => pb::JobStatus::JOB_STATUS_FAILED,
    });
    pb::Job {
        id: job.id,
        item_id: job.item_id,
        kind: job.kind,
        status,
        retry_count: job.retry_count,
        max_retries: job.max_retries,
        error_message: job.error_message,
        created_at: job.created_at,
        started_at: job.started_at,
        completed_at: job.completed_at,
        progress_current: job.progress_current,
        progress_total: job.progress_total,
        progress_message: job.progress_message,
        ..Default::default()
    }
}

pub fn pb_kind_count(kc: &KindCount) -> pb::KindCount {
    pb::KindCount {
        kind: pb_item_kind(kc.kind),
        count: kc.count,
        ..Default::default()
    }
}

pub fn pb_web_access(state: WebAccess) -> pb::WebAccessState {
    pb::WebAccessState {
        enabled: state.enabled,
        url: state.url,
        error: state.error,
        ..Default::default()
    }
}

pub fn pb_change_event(change: LibraryChange) -> pb::WatchChangesResponse {
    use pb::watch_changes_response::Change;
    let payload = match change {
        LibraryChange::ItemsChanged { ids } => Change::ItemsChanged(Box::new(pb::IdsChange {
            ids,
            ..Default::default()
        })),
        LibraryChange::ItemsRemoved { ids } => Change::ItemsRemoved(Box::new(pb::IdsChange {
            ids,
            ..Default::default()
        })),
        LibraryChange::SpacesChanged {} => Change::SpacesChanged(true),
        LibraryChange::JobsChanged { item_ids } => Change::JobsChanged(Box::new(pb::IdsChange {
            ids: item_ids,
            ..Default::default()
        })),
        LibraryChange::LibraryReplaced {} => Change::LibraryReplaced(true),
        LibraryChange::SearchIndexReady {} => Change::SearchIndexReady(true),
    };
    pb::WatchChangesResponse {
        change: Some(payload),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_paths_empty_card_metadata_and_moves_owned_scope() {
        let empty = CardMetadata::default();
        assert!(is_card_metadata_empty(&empty));

        let non_empty = CardMetadata {
            author: Some(serde_json::Value::String("Ada".to_owned())),
            ..Default::default()
        };
        assert!(!is_card_metadata_empty(&non_empty));

        let scope = from_pb_card_scope_owned(Some(pb::CardScope {
            scope: Some(pb::card_scope::Scope::SpaceId("sp-42".to_owned())),
            ..Default::default()
        }));
        assert_eq!(
            scope,
            CardScope::Space {
                space_id: "sp-42".to_owned(),
            }
        );
        assert_eq!(from_pb_card_scope_owned(None), CardScope::Active {});
    }

    #[test]
    fn preallocates_pb_spaces_and_moves_owned_space_query() {
        let query = from_pb_space_query_owned(Some(pb::SpaceQuery {
            text: Some("rust".to_owned()),
            kind: Some("article".to_owned()),
            ..Default::default()
        }))
        .expect("query");
        assert_eq!(query.text.as_deref(), Some("rust"));
        assert_eq!(query.kind.as_deref(), Some("article"));
        assert!(from_pb_space_query_owned(None).is_none());

        let input = vec![
            Space {
                id: "s1".to_owned(),
                name: "Reading".to_owned(),
                color: SpaceColor::Blue,
                query: SpaceQuery {
                    text: None,
                    kind: None,
                },
                kind: SpaceKind::Regular,
                position: 0,
                created_at: 1,
                updated_at: 2,
                item_count: Some(3),
            },
            Space {
                id: "s2".to_owned(),
                name: "Articles".to_owned(),
                color: SpaceColor::Green,
                query,
                kind: SpaceKind::Smart,
                position: 1,
                created_at: 4,
                updated_at: 5,
                item_count: Some(6),
            },
        ];
        let out = pb_spaces(input);
        assert_eq!(out.len(), 2);
        assert!(out.capacity() >= 2);
        assert_eq!(out[0].id, "s1");
        assert_eq!(out[1].id, "s2");
    }
}
