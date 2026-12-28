#![allow(refining_impl_trait, clippy::unused_async_trait_impl)]
//! Native `ConnectRPC` implementation of `dev.getinkling.v1.LibraryService`.

use crate::services::convert::{
    authorize_state, db_err, from_pb_card_scope_owned, from_pb_similarity_by, from_pb_space_color,
    from_pb_space_kind, from_pb_space_query_owned, lib_err, pb_card, pb_change_event,
    pb_item_detail, pb_job, pb_kind_count, pb_space, pb_spaces, pb_web_access, require_desktop,
    search_err,
};
use crate::state::{AppState, MAX_CONSECUTIVE_WATCH_LAGS, WatchSubscriberLease};
use buffa::MessageField;
use connectrpc::{
    ConnectError, ErrorCode, RequestContext, Response, ServiceRequest, ServiceResult, ServiceStream,
};
use futures_util::StreamExt;
use inkling_core::new_id;
use inkling_media::{DEFAULT_THUMBNAIL_MAX_EDGE, generate_thumbnail};
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_protocol::rpc::{
    CaptureUrlInput, CreateNoteInput, CreateQuoteInput, CreateSpaceInput, UpdateItemInput,
    UpdateSpaceInput,
};
use inkling_protocol::{LibraryChange, LibraryError};
use inkling_search::{SearchOptions, search_library, shuffle, space_page};
use serde_json::{Map, Value};
use std::fs;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;

/// Maximum number of item or entity IDs permitted in a single `ConnectRPC` batch call.
pub const MAX_BATCH_IDS: usize = 500;
/// Maximum byte length permitted for an individual entity ID in batch calls.
const MAX_ID_BYTES: usize = 256;

fn validate_batch_ids(ids: &[String], field: &str) -> Result<(), ConnectError> {
    if ids.len() > MAX_BATCH_IDS {
        return Err(ConnectError::new(
            ErrorCode::InvalidArgument,
            format!("{field} exceeds maximum batch size of {MAX_BATCH_IDS}"),
        ));
    }
    if ids.iter().any(|id| id.len() > MAX_ID_BYTES) {
        return Err(ConnectError::new(
            ErrorCode::InvalidArgument,
            format!("{field} contains an ID exceeding {MAX_ID_BYTES} bytes"),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct LibraryServiceImpl {
    state: AppState,
}

impl LibraryServiceImpl {
    pub fn new(state: AppState) -> Self {
        Self { state }
    }
}

fn convert_cards_to_pb(cards: Vec<inkling_protocol::LibraryCard>) -> Vec<pb::LibraryCard> {
    let mut out = Vec::with_capacity(cards.len());
    for card in cards {
        out.push(pb_card(card));
    }
    out
}

fn collect_archived_cards_and_ids(
    moved: Vec<inkling_protocol::LibraryCard>,
) -> (Vec<String>, Vec<pb::LibraryCard>) {
    let mut changed = Vec::with_capacity(moved.len());
    let mut cards = Vec::with_capacity(moved.len());
    for card in moved {
        changed.push(card.id.clone());
        cards.push(pb_card(card));
    }
    (changed, cards)
}

fn parse_optional_map(raw: Option<String>) -> Option<Map<String, Value>> {
    raw.and_then(|s| serde_json::from_str::<Map<String, Value>>(&s).ok())
}

fn sanitize_file_name(raw: &str) -> String {
    const MAX_LEN: usize = 120;
    let mut clean = String::with_capacity(raw.len().min(MAX_LEN));
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
            clean.push(ch);
            if clean.len() == MAX_LEN {
                break;
            }
        }
    }
    if clean.is_empty() || clean == "." || clean == ".." {
        "file.bin".to_owned()
    } else {
        clean
    }
}

impl pb::LibraryService for LibraryServiceImpl {
    async fn get_status(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetStatusRequest>,
    ) -> ServiceResult<pb::GetStatusResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let st = self.state.db.status().await.map_err(db_err)?;
        Response::ok(pb::GetStatusResponse {
            database_path: st.database_path,
            fts5_enabled: st.fts5_enabled,
            schema_version: st.schema_version,
            search_indexing: st.search_indexing,
            item_count: st.item_count,
            ..Default::default()
        })
    }

    async fn get_kind_counts(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetKindCountsRequest>,
    ) -> ServiceResult<pb::GetKindCountsResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let raw_counts = self.state.db.kind_counts().await.map_err(db_err)?;
        let mut counts = Vec::with_capacity(raw_counts.len());
        for kc in &raw_counts {
            counts.push(pb_kind_count(kc));
        }
        Response::ok(pb::GetKindCountsResponse {
            counts,
            ..Default::default()
        })
    }

    async fn list_cards(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ListCardsRequest>,
    ) -> ServiceResult<pb::ListCardsResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let scope = from_pb_card_scope_owned(req.scope.into_option());
        let page = space_page(
            &self.state.db,
            Some(&self.state.embedder),
            &scope,
            req.cursor.as_deref(),
            req.limit,
        )
        .await
        .map_err(search_err)?;
        Response::ok(pb::ListCardsResponse {
            cards: convert_cards_to_pb(page.cards),
            next: page.next,
            total: page.total,
            ..Default::default()
        })
    }

    async fn get_cards_by_id(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::GetCardsByIdRequest>,
    ) -> ServiceResult<pb::GetCardsByIdResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        validate_batch_ids(&req.ids, "ids")?;
        let raw_cards = self.state.db.cards_by_id(&req.ids).await.map_err(db_err)?;
        let cards = convert_cards_to_pb(raw_cards);
        Response::ok(pb::GetCardsByIdResponse {
            cards,
            ..Default::default()
        })
    }

    async fn get_item(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::GetItemRequest>,
    ) -> ServiceResult<pb::GetItemResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let item = self
            .state
            .db
            .get_item(&req.id)
            .await
            .map_err(db_err)?
            .map(|r| pb_item_detail(r.detail, r.has_article_content, false));
        Response::ok(pb::GetItemResponse {
            item: item.map_or_else(MessageField::none, MessageField::some),
            ..Default::default()
        })
    }

    async fn get_article_html(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::GetArticleHtmlRequest>,
    ) -> ServiceResult<pb::GetArticleHtmlResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        if req.id.trim().is_empty()
            || self
                .state
                .db
                .get_item(&req.id)
                .await
                .map_err(db_err)?
                .is_none()
        {
            return Err(ConnectError::new(
                ErrorCode::NotFound,
                format!("item not found: {}", req.id),
            ));
        }
        let html = self
            .state
            .db
            .get_article_html(&req.id)
            .await
            .map_err(db_err)?;
        Response::ok(pb::GetArticleHtmlResponse {
            html,
            ..Default::default()
        })
    }

    async fn search_items(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SearchItemsRequest>,
    ) -> ServiceResult<pb::SearchItemsResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let raw_cards = search_library(
            &self.state.db,
            Some(&self.state.embedder),
            &req.query,
            &SearchOptions {
                limit: req.limit,
                semantic: req.semantic,
                instant: req.instant,
            },
        )
        .await
        .map_err(search_err)?;
        let cards = convert_cards_to_pb(raw_cards);
        Response::ok(pb::SearchItemsResponse {
            cards,
            ..Default::default()
        })
    }

    async fn find_similar(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::FindSimilarRequest>,
    ) -> ServiceResult<pb::FindSimilarResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let raw_cards = self
            .state
            .db
            .similar_items(&req.id, from_pb_similarity_by(req.by), req.limit)
            .await
            .map_err(db_err)?;
        let cards = convert_cards_to_pb(raw_cards);
        Response::ok(pb::FindSimilarResponse {
            cards,
            ..Default::default()
        })
    }

    async fn shuffle_cards(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ShuffleCardsRequest>,
    ) -> ServiceResult<pb::ShuffleCardsResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let raw_cards = shuffle(
            &self.state.db,
            Some(&self.state.embedder),
            req.space_id.as_deref(),
            req.limit,
        )
        .await
        .map_err(search_err)?;
        let cards = convert_cards_to_pb(raw_cards);
        Response::ok(pb::ShuffleCardsResponse {
            cards,
            ..Default::default()
        })
    }

    async fn create_note(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::CreateNoteRequest>,
    ) -> ServiceResult<pb::CreateNoteResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let created = self
            .state
            .db
            .create_note(CreateNoteInput {
                title: req.title,
                body: req.body,
                metadata: parse_optional_map(req.metadata_json),
                sample: Some(req.sample),
            })
            .await
            .map_err(db_err)?;
        self.state.emit_item_changed(&created.detail.id);
        Response::ok(pb::CreateNoteResponse {
            item: MessageField::some(pb_item_detail(created.detail, false, created.existing)),
            ..Default::default()
        })
    }

    async fn create_quote(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::CreateQuoteRequest>,
    ) -> ServiceResult<pb::CreateQuoteResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let created = self
            .state
            .db
            .create_quote(CreateQuoteInput {
                body: req.body,
                attribution: req.attribution,
                source_url: req.source_url,
                metadata: parse_optional_map(req.metadata_json),
                sample: Some(req.sample),
            })
            .await
            .map_err(db_err)?;
        self.state.emit_item_changed(&created.detail.id);
        Response::ok(pb::CreateQuoteResponse {
            item: MessageField::some(pb_item_detail(created.detail, false, created.existing)),
            ..Default::default()
        })
    }

    async fn capture_url(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::CaptureUrlRequest>,
    ) -> ServiceResult<pb::CaptureUrlResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let captured = self
            .state
            .db
            .capture_url(CaptureUrlInput {
                source_url: req.source_url,
                capture_source: req.capture_source,
                title: req.title,
            })
            .await
            .map_err(db_err)?;
        if !captured.existing {
            let _ = self
                .state
                .db
                .enqueue_job(&captured.detail.id, "extract-url", 3)
                .await
                .map_err(db_err)?;
            self.state.emit_item_changed(&captured.detail.id);
        }
        Response::ok(pb::CaptureUrlResponse {
            item: MessageField::some(pb_item_detail(captured.detail, false, captured.existing)),
            ..Default::default()
        })
    }

    async fn save_file(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SaveFileRequest>,
    ) -> ServiceResult<pb::SaveFileResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let item_id = new_id();
        let safe_name = sanitize_file_name(&req.file_name);
        let target = self
            .state
            .paths
            .plan_item_asset(&item_id, &safe_name)
            .map_err(|e| lib_err(LibraryError::new(e.to_string())))?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| lib_err(LibraryError::new(e.to_string())))?;
        }
        fs::write(&target, &req.bytes).map_err(|e| lib_err(LibraryError::new(e.to_string())))?;

        let mut thumb_rel = None;
        if let Ok(thumb) = generate_thumbnail(&req.bytes, DEFAULT_THUMBNAIL_MAX_EDGE) {
            let thumb_path = self
                .state
                .paths
                .plan_item_asset(&item_id, "thumb.png")
                .map_err(|e| lib_err(LibraryError::new(e.to_string())))?;
            fs::write(&thumb_path, &thumb.bytes)
                .map_err(|e| lib_err(LibraryError::new(e.to_string())))?;
            thumb_rel = Some(format!("assets/items/{item_id}/thumb.png"));
        }

        let created = self
            .state
            .db
            .create_note(CreateNoteInput {
                title: Some(safe_name.clone()),
                body: String::new(),
                metadata: None,
                sample: Some(req.sample),
            })
            .await
            .map_err(db_err)?;
        let _ = self
            .state
            .db
            .update_item(UpdateItemInput {
                id: created.detail.id.clone(),
                title: None,
                description: None,
                body: None,
                body_format: None,
                note: None,
                source_url: None,
                source_label: None,
                local_asset_path: Some(format!("assets/items/{item_id}/{safe_name}")),
                thumbnail_path: thumb_rel,
                metadata: None,
                metadata_patch: None,
            })
            .await
            .map_err(db_err)?;

        self.state.emit_item_changed(&created.detail.id);
        Response::ok(pb::SaveFileResponse {
            item: MessageField::some(pb_item_detail(created.detail, false, false)),
            ..Default::default()
        })
    }

    async fn update_item(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::UpdateItemRequest>,
    ) -> ServiceResult<pb::UpdateItemResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let id = req.id.clone();
        let card = self
            .state
            .db
            .update_item(UpdateItemInput {
                id: req.id,
                title: req.title,
                description: req.description,
                body: req.body,
                body_format: req.body_format,
                note: req.note,
                source_url: req.source_url,
                source_label: req.source_label,
                local_asset_path: req.local_asset_path,
                thumbnail_path: req.thumbnail_path,
                metadata: parse_optional_map(req.metadata_json),
                metadata_patch: parse_optional_map(req.metadata_patch_json),
            })
            .await
            .map_err(db_err)?;
        self.state
            .emit(LibraryChange::ItemsChanged { ids: vec![id] });
        Response::ok(pb::UpdateItemResponse {
            card: MessageField::some(pb_card(card)),
            ..Default::default()
        })
    }

    async fn set_archived(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SetArchivedRequest>,
    ) -> ServiceResult<pb::SetArchivedResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let card = self
            .state
            .db
            .set_archived(&req.id, req.archived)
            .await
            .map_err(db_err)?;
        self.state
            .emit(LibraryChange::ItemsChanged { ids: vec![req.id] });
        Response::ok(pb::SetArchivedResponse {
            card: MessageField::some(pb_card(card)),
            ..Default::default()
        })
    }

    async fn set_archived_many(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SetArchivedManyRequest>,
    ) -> ServiceResult<pb::SetArchivedManyResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        validate_batch_ids(&req.ids, "ids")?;
        let moved = self
            .state
            .db
            .set_archived_many(&req.ids, req.archived)
            .await
            .map_err(db_err)?;
        let (changed, cards) = collect_archived_cards_and_ids(moved);
        if !changed.is_empty() {
            self.state
                .emit(LibraryChange::ItemsChanged { ids: changed });
        }
        Response::ok(pb::SetArchivedManyResponse {
            cards,
            ..Default::default()
        })
    }

    async fn delete_item(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::DeleteItemRequest>,
    ) -> ServiceResult<pb::DeleteItemResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        self.state.db.delete_item(&req.id).await.map_err(db_err)?;
        self.state
            .emit(LibraryChange::ItemsRemoved { ids: vec![req.id] });
        Response::ok(pb::DeleteItemResponse::default())
    }

    async fn delete_archived(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::DeleteArchivedRequest>,
    ) -> ServiceResult<pb::DeleteArchivedResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let ids = self.state.db.delete_archived().await.map_err(db_err)?;
        self.state.emit_items_removed(&ids);
        Response::ok(pb::DeleteArchivedResponse {
            ids,
            ..Default::default()
        })
    }

    async fn list_spaces(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::ListSpacesRequest>,
    ) -> ServiceResult<pb::ListSpacesResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let raw_spaces = self.state.db.list_spaces().await.map_err(db_err)?;
        let spaces = pb_spaces(raw_spaces);
        Response::ok(pb::ListSpacesResponse {
            spaces,
            ..Default::default()
        })
    }

    async fn create_space(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::CreateSpaceRequest>,
    ) -> ServiceResult<pb::CreateSpaceResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        if req.name.trim().is_empty() {
            return Err(ConnectError::new(
                ErrorCode::InvalidArgument,
                "space name cannot be blank",
            ));
        }
        let space = self
            .state
            .db
            .create_space(CreateSpaceInput {
                name: req.name,
                color: from_pb_space_color(req.color),
                query: from_pb_space_query_owned(req.query.into_option()),
                kind: from_pb_space_kind(req.kind),
            })
            .await
            .map_err(db_err)?;
        self.state.emit(LibraryChange::SpacesChanged {});
        Response::ok(pb::CreateSpaceResponse {
            space: MessageField::some(pb_space(space)),
            ..Default::default()
        })
    }

    async fn update_space(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::UpdateSpaceRequest>,
    ) -> ServiceResult<pb::UpdateSpaceResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        if req.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
            return Err(ConnectError::new(
                ErrorCode::InvalidArgument,
                "space name cannot be blank",
            ));
        }
        let space = self
            .state
            .db
            .update_space(UpdateSpaceInput {
                id: req.id,
                name: req.name,
                color: req.color.and_then(from_pb_space_color),
                query: from_pb_space_query_owned(req.query.into_option()),
                position: req.position,
            })
            .await
            .map_err(db_err)?;
        self.state.emit(LibraryChange::SpacesChanged {});
        Response::ok(pb::UpdateSpaceResponse {
            space: MessageField::some(pb_space(space)),
            ..Default::default()
        })
    }

    async fn delete_space(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::DeleteSpaceRequest>,
    ) -> ServiceResult<pb::DeleteSpaceResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        if let Some(snap) = self.state.db.delete_space(&req.id).await.map_err(db_err)? {
            if let Ok(mut guard) = self.state.deleted_spaces.lock() {
                guard.insert(req.id, snap);
            }
            self.state.emit(LibraryChange::SpacesChanged {});
        }
        Response::ok(pb::DeleteSpaceResponse::default())
    }

    async fn restore_space(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::RestoreSpaceRequest>,
    ) -> ServiceResult<pb::RestoreSpaceResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let snap = self
            .state
            .deleted_spaces
            .lock()
            .ok()
            .and_then(|mut g| g.remove(&req.id))
            .ok_or_else(|| {
                ConnectError::new(
                    ErrorCode::NotFound,
                    "deleted space snapshot is no longer available",
                )
            })?;
        let raw_spaces = self.state.db.restore_space(snap).await.map_err(db_err)?;
        let spaces = pb_spaces(raw_spaces);
        self.state.emit(LibraryChange::SpacesChanged {});
        Response::ok(pb::RestoreSpaceResponse {
            spaces,
            ..Default::default()
        })
    }

    async fn swap_spaces(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SwapSpacesRequest>,
    ) -> ServiceResult<pb::SwapSpacesResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let raw_spaces = self
            .state
            .db
            .swap_spaces(&req.first_id, &req.second_id)
            .await
            .map_err(db_err)?;
        let spaces = pb_spaces(raw_spaces);
        self.state.emit(LibraryChange::SpacesChanged {});
        Response::ok(pb::SwapSpacesResponse {
            spaces,
            ..Default::default()
        })
    }

    async fn add_items_to_space(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::AddItemsToSpaceRequest>,
    ) -> ServiceResult<pb::AddItemsToSpaceResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        validate_batch_ids(&req.item_ids, "item_ids")?;
        let changed = self
            .state
            .db
            .add_many_to_space(&req.space_id, &req.item_ids)
            .await
            .map_err(db_err)?;
        if !changed.is_empty() {
            self.state.emit(LibraryChange::SpacesChanged {});
        }
        Response::ok(pb::AddItemsToSpaceResponse {
            changed_item_ids: changed,
            ..Default::default()
        })
    }

    async fn remove_items_from_space(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::RemoveItemsFromSpaceRequest>,
    ) -> ServiceResult<pb::RemoveItemsFromSpaceResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        validate_batch_ids(&req.item_ids, "item_ids")?;
        let changed = self
            .state
            .db
            .remove_many_from_space(&req.space_id, &req.item_ids)
            .await
            .map_err(db_err)?;
        if !changed.is_empty() {
            self.state.emit(LibraryChange::SpacesChanged {});
        }
        Response::ok(pb::RemoveItemsFromSpaceResponse {
            changed_item_ids: changed,
            ..Default::default()
        })
    }

    async fn list_jobs(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ListJobsRequest>,
    ) -> ServiceResult<pb::ListJobsResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let raw_jobs = self
            .state
            .db
            .jobs_for(&req.item_ids)
            .await
            .map_err(db_err)?;
        let mut jobs = Vec::with_capacity(raw_jobs.len());
        for job in raw_jobs {
            jobs.push(pb_job(job));
        }
        Response::ok(pb::ListJobsResponse {
            jobs,
            ..Default::default()
        })
    }

    async fn get_active_jobs(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetActiveJobsRequest>,
    ) -> ServiceResult<pb::GetActiveJobsResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let count = self.state.db.active_jobs().await.map_err(db_err)?;
        Response::ok(pb::GetActiveJobsResponse {
            count,
            ..Default::default()
        })
    }

    async fn retry_job(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::RetryJobRequest>,
    ) -> ServiceResult<pb::RetryJobResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let retried = self.state.db.retry_job(&req.job_id).await.map_err(db_err)?;
        Response::ok(pb::RetryJobResponse {
            retried,
            ..Default::default()
        })
    }

    async fn get_web_access(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetWebAccessRequest>,
    ) -> ServiceResult<pb::GetWebAccessResponse> {
        let scope = authorize_state(&self.state, &ctx)?;
        require_desktop(scope, "GetWebAccess")?;
        Response::ok(pb::GetWebAccessResponse {
            state: MessageField::some(pb_web_access(self.state.current_web_access())),
            ..Default::default()
        })
    }

    async fn set_web_access(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SetWebAccessRequest>,
    ) -> ServiceResult<pb::SetWebAccessResponse> {
        let scope = authorize_state(&self.state, &ctx)?;
        require_desktop(scope, "SetWebAccess")?;
        let req = request.to_owned_message();
        let mut access = self.state.current_web_access();
        access.enabled = req.enabled;
        if let Ok(mut guard) = self.state.web_access.lock() {
            guard.clone_from(&access);
        }
        Response::ok(pb::SetWebAccessResponse {
            state: MessageField::some(pb_web_access(access)),
            ..Default::default()
        })
    }

    async fn reset_web_access(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::ResetWebAccessRequest>,
    ) -> ServiceResult<pb::ResetWebAccessResponse> {
        let scope = authorize_state(&self.state, &ctx)?;
        require_desktop(scope, "ResetWebAccess")?;
        let _ = self.state.rotate_pairing_token();
        Response::ok(pb::ResetWebAccessResponse {
            state: MessageField::some(pb_web_access(self.state.current_web_access())),
            ..Default::default()
        })
    }

    async fn get_item_content(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::GetItemContentRequest>,
    ) -> ServiceResult<pb::GetItemContentResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        if req.id.trim().is_empty() {
            return Err(ConnectError::new(
                ErrorCode::NotFound,
                "item not found".to_owned(),
            ));
        }
        let content = self
            .state
            .db
            .get_item_content(&req.id)
            .await
            .map_err(db_err)?;
        Response::ok(pb::GetItemContentResponse {
            body: content.body,
            body_format: content.body_format,
            note: String::new(),
            ..Default::default()
        })
    }

    async fn save_screenshot(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SaveScreenshotRequest>,
    ) -> ServiceResult<pb::SaveScreenshotResponse> {
        let scope = authorize_state(&self.state, &ctx)?;
        require_desktop(scope, "SaveScreenshot")?;
        let req = request.to_owned_message();
        let saved = self
            .state
            .db
            .create_note(CreateNoteInput {
                title: Some(req.file_name.clone()),
                body: String::new(),
                metadata: None,
                sample: Some(false),
            })
            .await
            .map_err(db_err)?;
        let dir = self
            .state
            .paths
            .item_assets_dir(&saved.detail.id)
            .map_err(|e| ConnectError::new(ErrorCode::InvalidArgument, e.to_string()))?;
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
        let safe = std::path::Path::new(&req.file_name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("screenshot.png");
        tokio::fs::write(dir.join(safe), &req.data)
            .await
            .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
        self.state.emit(LibraryChange::ItemsChanged {
            ids: vec![saved.detail.id],
        });
        Response::ok(pb::SaveScreenshotResponse {
            saved: true,
            ..Default::default()
        })
    }

    async fn get_sample_count(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetSampleCountRequest>,
    ) -> ServiceResult<pb::GetSampleCountResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let count = self.state.db.sample_count().await.map_err(db_err)?;
        Response::ok(pb::GetSampleCountResponse {
            count,
            ..Default::default()
        })
    }

    async fn remove_samples(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::RemoveSamplesRequest>,
    ) -> ServiceResult<pb::RemoveSamplesResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let deleted_ids = self.state.db.remove_samples().await.map_err(db_err)?;
        self.state.emit_items_removed(&deleted_ids);
        Response::ok(pb::RemoveSamplesResponse {
            deleted_ids,
            ..Default::default()
        })
    }

    async fn list_item_spaces(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ListItemSpacesRequest>,
    ) -> ServiceResult<pb::ListItemSpacesResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let space_ids = self
            .state
            .db
            .item_spaces(&req.item_id)
            .await
            .map_err(db_err)?;
        Response::ok(pb::ListItemSpacesResponse {
            space_ids,
            ..Default::default()
        })
    }

    async fn list_item_space_exclusions(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ListItemSpaceExclusionsRequest>,
    ) -> ServiceResult<pb::ListItemSpaceExclusionsResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let space_ids = self
            .state
            .db
            .item_space_exclusions(&req.item_id)
            .await
            .map_err(db_err)?;
        Response::ok(pb::ListItemSpaceExclusionsResponse {
            space_ids,
            ..Default::default()
        })
    }

    async fn wait_for_idle_jobs(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::WaitForIdleJobsRequest>,
    ) -> ServiceResult<pb::WaitForIdleJobsResponse> {
        let scope = authorize_state(&self.state, &ctx)?;
        require_desktop(scope, "WaitForIdleJobs")?;
        for _ in 0..200 {
            if self.state.db.active_jobs().await.map_err(db_err)? == 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        Response::ok(pb::WaitForIdleJobsResponse::default())
    }

    async fn run_ocr(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::RunOcrRequest>,
    ) -> ServiceResult<pb::RunOcrResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let text = crate::services::library_ops::run_item_ocr(&self.state, &req.item_id).await?;
        Response::ok(pb::RunOcrResponse {
            text,
            ..Default::default()
        })
    }

    async fn export_library(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ExportLibraryRequest>,
    ) -> ServiceResult<pb::ExportLibraryResponse> {
        let scope = authorize_state(&self.state, &ctx)?;
        require_desktop(scope, "ExportLibrary")?;
        let req = request.to_owned_message();
        let report = inkling_sync::export_library(
            &self.state.db,
            &self.state.paths,
            std::path::Path::new(&req.destination),
        )
        .await
        .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
        Response::ok(pb::ExportLibraryResponse {
            items: report.items,
            spaces: report.spaces,
            directory: report.directory,
            exported_at: inkling_core::now_millis(),
            ..Default::default()
        })
    }

    async fn import_library(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ImportLibraryRequest>,
    ) -> ServiceResult<pb::ImportLibraryResponse> {
        let scope = authorize_state(&self.state, &ctx)?;
        require_desktop(scope, "ImportLibrary")?;
        let req = request.to_owned_message();
        let report = inkling_sync::import_library(
            &self.state.db,
            std::path::Path::new(&req.export_directory),
        )
        .await
        .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
        self.state.emit(LibraryChange::LibraryReplaced {});
        Response::ok(pb::ImportLibraryResponse {
            imported: report.imported_items,
            skipped: report.skipped_duplicate_items,
            spaces: report.imported_spaces,
            ..Default::default()
        })
    }

    async fn import_links(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ImportLinksRequest>,
    ) -> ServiceResult<pb::ImportLinksResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let resp = crate::services::library_ops::handle_import_links(
            &self.state,
            request.to_owned_message(),
        )
        .await?;
        Response::ok(resp)
    }

    async fn undo_link_import(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::UndoLinkImportRequest>,
    ) -> ServiceResult<pb::UndoLinkImportResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let undo = inkling_sync::undo_link_import(&self.state.db, &req.batch)
            .await
            .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
        self.state.emit_items_removed(&undo.removed);
        Response::ok(pb::UndoLinkImportResponse {
            deleted: u64::try_from(undo.removed.len()).unwrap_or(u64::MAX),
            kept: undo.kept,
            ..Default::default()
        })
    }

    async fn get_last_link_import(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetLastLinkImportRequest>,
    ) -> ServiceResult<pb::GetLastLinkImportResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        Response::ok(pb::GetLastLinkImportResponse::default())
    }

    async fn get_last_export(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetLastExportRequest>,
    ) -> ServiceResult<pb::GetLastExportResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        Response::ok(pb::GetLastExportResponse::default())
    }

    async fn get_library_size(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetLibrarySizeRequest>,
    ) -> ServiceResult<pb::GetLibrarySizeResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let root = self.state.paths.root().to_path_buf();
        let bytes = tokio::task::spawn_blocking(move || {
            crate::services::library_ops::compute_dir_size(&root)
        })
        .await
        .unwrap_or(0);
        Response::ok(pb::GetLibrarySizeResponse {
            bytes,
            ..Default::default()
        })
    }

    async fn get_onboarding_completed(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetOnboardingCompletedRequest>,
    ) -> ServiceResult<pb::GetOnboardingCompletedResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let completed = self.state.db.onboarding_completed().await.map_err(db_err)?;
        Response::ok(pb::GetOnboardingCompletedResponse {
            completed,
            ..Default::default()
        })
    }

    async fn complete_onboarding(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::CompleteOnboardingRequest>,
    ) -> ServiceResult<pb::CompleteOnboardingResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        self.state.db.complete_onboarding().await.map_err(db_err)?;
        Response::ok(pb::CompleteOnboardingResponse::default())
    }

    async fn get_agent_access(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetAgentAccessRequest>,
    ) -> ServiceResult<pb::GetAgentAccessResponse> {
        let scope = authorize_state(&self.state, &ctx)?;
        require_desktop(scope, "GetAgentAccess")?;
        let access = self.state.current_agent_access();
        Response::ok(pb::GetAgentAccessResponse {
            access: MessageField::some(pb::AgentAccessState {
                read: access.read,
                save: access.save,
                ..Default::default()
            }),
            ..Default::default()
        })
    }

    async fn set_agent_access(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SetAgentAccessRequest>,
    ) -> ServiceResult<pb::SetAgentAccessResponse> {
        let scope = authorize_state(&self.state, &ctx)?;
        require_desktop(scope, "SetAgentAccess")?;
        let req = request.to_owned_message();
        if let Ok(mut guard) = self.state.agent_access.lock() {
            guard.read = req.read;
            guard.save = req.save;
        }
        let _ = self
            .state
            .db
            .set_setting("agent_access_read", if req.read { "true" } else { "false" })
            .await;
        let _ = self
            .state
            .db
            .set_setting("agent_access_save", if req.save { "true" } else { "false" })
            .await;
        Response::ok(pb::SetAgentAccessResponse {
            access: MessageField::some(pb::AgentAccessState {
                read: req.read,
                save: req.save,
                ..Default::default()
            }),
            ..Default::default()
        })
    }

    async fn watch_changes(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::WatchChangesRequest>,
    ) -> ServiceResult<ServiceStream<pb::WatchChangesResponse>> {
        let _ = authorize_state(&self.state, &ctx)?;
        let Some((rx, lease)) = self.state.try_subscribe_changes() else {
            return Err(ConnectError::new(
                ErrorCode::ResourceExhausted,
                "too many active WatchChanges subscribers",
            ));
        };
        Response::ok(watch_changes_stream_bounded(
            rx,
            Some(lease),
            MAX_CONSECUTIVE_WATCH_LAGS,
        ))
    }
}

#[cfg(test)]
fn watch_changes_stream(
    rx: broadcast::Receiver<LibraryChange>,
) -> ServiceStream<pb::WatchChangesResponse> {
    watch_changes_stream_bounded(rx, None, MAX_CONSECUTIVE_WATCH_LAGS)
}

fn watch_changes_stream_bounded(
    rx: broadcast::Receiver<LibraryChange>,
    lease: Option<WatchSubscriberLease>,
    max_consecutive_lags: u32,
) -> ServiceStream<pb::WatchChangesResponse> {
    let stream = futures_util::stream::unfold(
        (BroadcastStream::new(rx), lease, 0_u32, false),
        move |(mut inner, lease, mut consecutive_lags, terminated)| async move {
            if terminated {
                return None;
            }
            let item = inner.next().await?;
            match item {
                Ok(change) => {
                    consecutive_lags = 0;
                    Some((
                        Ok(pb_change_event(change)),
                        (inner, lease, consecutive_lags, false),
                    ))
                }
                Err(BroadcastStreamRecvError::Lagged(skipped)) => {
                    consecutive_lags = consecutive_lags.saturating_add(1);
                    if consecutive_lags > max_consecutive_lags {
                        tracing::warn!(
                            skipped,
                            consecutive_lags,
                            "watch_changes subscriber exceeded lag threshold; closing stream"
                        );
                        return Some((
                            Err(ConnectError::new(
                                ErrorCode::ResourceExhausted,
                                "WatchChanges subscriber lagged beyond queue depth threshold",
                            )),
                            (inner, lease, consecutive_lags, true),
                        ));
                    }
                    tracing::warn!(
                        skipped,
                        consecutive_lags,
                        "watch_changes subscriber lagged; emitting synthetic SpacesChanged resync"
                    );
                    Some((
                        Ok(pb_change_event(LibraryChange::SpacesChanged {})),
                        (inner, lease, consecutive_lags, false),
                    ))
                }
            }
        },
    );
    Box::pin(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn watch_changes_emits_synthetic_resync_event_when_lagged() {
        let (tx, rx) = broadcast::channel(2);
        let mut stream = watch_changes_stream(rx);

        // Overflow the 2-slot broadcast buffer so the subscriber lags.
        for i in 0..5 {
            let _ = tx.send(LibraryChange::ItemsChanged {
                ids: vec![format!("item-{i}")],
            });
        }

        let first = stream
            .next()
            .await
            .expect("stream yielded")
            .expect("ok event");
        assert!(matches!(
            first.change,
            Some(pb::watch_changes_response::Change::SpacesChanged(true))
        ));

        // Subsequent buffered events continue to flow normally.
        let second = stream
            .next()
            .await
            .expect("second event")
            .expect("ok event");
        assert!(matches!(
            second.change,
            Some(pb::watch_changes_response::Change::ItemsChanged(_))
        ));
    }

    #[tokio::test]
    async fn create_and_update_space_reject_blank_names_with_invalid_argument() {
        use axum::body::Body;
        use axum::http::{Request, StatusCode, header};
        use inkling_core::LibraryPaths;
        use inkling_db::LibraryDb;
        use serde_json::json;
        use tempfile::tempdir;
        use tower::ServiceExt;

        let dir = tempdir().expect("tempdir");
        let paths = LibraryPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");
        let db = LibraryDb::open_in_memory().await.expect("db");
        let state = AppState::new(db, paths);
        let token = state.current_pairing_token();
        let app = crate::build_router(state);

        // Blank CreateSpace name returns 400 / invalid_argument.
        let create_blank = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/dev.getinkling.v1.LibraryService/CreateSpace")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::from(
                        serde_json::to_vec(&json!({ "name": "   \t\n  " })).expect("json"),
                    ))
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(create_blank.status(), StatusCode::BAD_REQUEST);
        let body = axum::body::to_bytes(create_blank.into_body(), 1024 * 64)
            .await
            .expect("body");
        let parsed: Value = serde_json::from_slice(&body).expect("json");
        assert_eq!(parsed["code"], "invalid_argument");

        // Blank UpdateSpace name returns 400 / invalid_argument even for absent space IDs.
        let update_blank = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/dev.getinkling.v1.LibraryService/UpdateSpace")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::from(
                        serde_json::to_vec(&json!({
                            "id": "missing-space",
                            "name": "   "
                        }))
                        .expect("json"),
                    ))
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(update_blank.status(), StatusCode::BAD_REQUEST);
        let body = axum::body::to_bytes(update_blank.into_body(), 1024 * 64)
            .await
            .expect("body");
        let parsed: Value = serde_json::from_slice(&body).expect("json");
        assert_eq!(parsed["code"], "invalid_argument");
    }

    #[tokio::test]
    async fn get_item_content_and_get_article_html_return_not_found_for_missing_items() {
        use axum::body::Body;
        use axum::http::{Request, StatusCode, header};
        use inkling_core::LibraryPaths;
        use inkling_db::LibraryDb;
        use serde_json::json;
        use tempfile::tempdir;
        use tower::ServiceExt;

        let dir = tempdir().expect("tempdir");
        let paths = LibraryPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");
        let db = LibraryDb::open_in_memory().await.expect("db");
        let note = db
            .create_note(CreateNoteInput {
                title: Some("Present".to_owned()),
                body: "hello".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");
        let state = AppState::new(db, paths);
        let token = state.current_pairing_token();
        let app = crate::build_router(state);

        for uri in [
            "/dev.getinkling.v1.LibraryService/GetItemContent",
            "/dev.getinkling.v1.LibraryService/GetArticleHtml",
        ] {
            let resp = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri(uri)
                        .header(header::CONTENT_TYPE, "application/json")
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .body(Body::from(
                            serde_json::to_vec(&json!({ "id": "does-not-exist" })).expect("json"),
                        ))
                        .expect("req"),
                )
                .await
                .expect("oneshot");
            assert_eq!(resp.status(), StatusCode::NOT_FOUND, "uri={uri}");
            let body = axum::body::to_bytes(resp.into_body(), 1024 * 64)
                .await
                .expect("body");
            let parsed: Value = serde_json::from_slice(&body).expect("json");
            assert_eq!(parsed["code"], "not_found", "uri={uri}");
        }

        // Existing item without articleHtml still succeeds with 200 OK.
        let ok_html = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/dev.getinkling.v1.LibraryService/GetArticleHtml")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::from(
                        serde_json::to_vec(&json!({ "id": note.detail.id })).expect("json"),
                    ))
                    .expect("req"),
            )
            .await
            .expect("oneshot");
        assert_eq!(ok_html.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn single_pass_archived_card_conversion_preserves_ids_and_order() {
        use inkling_db::LibraryDb;

        let db = LibraryDb::open_in_memory().await.expect("db");
        let first = db
            .create_note(CreateNoteInput {
                title: Some("First".to_owned()),
                body: "one".to_owned(),
                metadata: None,
                sample: Some(false),
            })
            .await
            .expect("first");
        let second = db
            .create_note(CreateNoteInput {
                title: Some("Second".to_owned()),
                body: "two".to_owned(),
                metadata: None,
                sample: Some(false),
            })
            .await
            .expect("second");

        let moved = db
            .set_archived_many(&[first.detail.id.clone(), second.detail.id.clone()], true)
            .await
            .expect("archive many");
        let expected_len = moved.len();
        let (ids, cards) = collect_archived_cards_and_ids(moved);
        assert_eq!(ids.len(), expected_len);
        assert_eq!(cards.len(), expected_len);
        assert!(cards.capacity() >= expected_len);
        for (id, card) in ids.iter().zip(cards.iter()) {
            assert_eq!(id, &card.id);
        }
    }

    #[test]
    fn sanitizes_file_names_with_bounded_preallocated_buffer() {
        assert_eq!(
            sanitize_file_name("report_2026-01.pdf"),
            "report_2026-01.pdf"
        );
        assert_eq!(sanitize_file_name("///"), "file.bin");
        assert_eq!(sanitize_file_name("."), "file.bin");
        assert_eq!(sanitize_file_name(".."), "file.bin");
        assert_eq!(sanitize_file_name(""), "file.bin");
        let long = "a".repeat(200);
        assert_eq!(sanitize_file_name(&long).len(), 120);
    }

    #[tokio::test]
    async fn caps_batch_id_arrays_across_library_and_space_handlers() {
        use axum::body::Body;
        use axum::http::{Request, StatusCode, header};
        use inkling_core::LibraryPaths;
        use inkling_db::LibraryDb;
        use serde_json::json;
        use tempfile::tempdir;
        use tower::ServiceExt;

        let dir = tempdir().expect("tempdir");
        let paths = LibraryPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");
        let db = LibraryDb::open_in_memory().await.expect("db");
        let state = AppState::new(db, paths);
        let token = state.current_pairing_token();
        let app = crate::build_router(state);

        let oversized: Vec<String> = (0..=MAX_BATCH_IDS).map(|i| format!("id-{i}")).collect();
        let cases = [
            (
                "/dev.getinkling.v1.LibraryService/GetCardsById",
                json!({ "ids": oversized }),
            ),
            (
                "/dev.getinkling.v1.LibraryService/SetArchivedMany",
                json!({ "ids": oversized, "archived": true }),
            ),
            (
                "/dev.getinkling.v1.LibraryService/AddItemsToSpace",
                json!({ "spaceId": "space-1", "itemIds": oversized }),
            ),
            (
                "/dev.getinkling.v1.LibraryService/RemoveItemsFromSpace",
                json!({ "spaceId": "space-1", "itemIds": oversized }),
            ),
        ];

        for (uri, payload) in cases {
            let resp = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri(uri)
                        .header(header::CONTENT_TYPE, "application/json")
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .body(Body::from(serde_json::to_vec(&payload).expect("json")))
                        .expect("req"),
                )
                .await
                .expect("oneshot");
            assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "uri={uri}");
        }

        // Exact boundary count passes validation cleanly.
        let at_limit: Vec<String> = (0..MAX_BATCH_IDS).map(|i| format!("id-{i}")).collect();
        assert!(validate_batch_ids(&at_limit, "ids").is_ok());
    }

    #[tokio::test]
    async fn bounds_watch_changes_subscribers_and_terminates_persistently_lagging_streams() {
        use crate::state::MAX_WATCH_SUBSCRIBERS;
        use inkling_core::LibraryPaths;
        use inkling_db::LibraryDb;
        use tempfile::tempdir;

        let dir = tempdir().expect("tempdir");
        let paths = LibraryPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");
        let db = LibraryDb::open_in_memory().await.expect("db");
        let state = AppState::new(db, paths);

        // Acquire up to MAX_WATCH_SUBSCRIBERS leases; next attempt must fail closed.
        let mut active = Vec::with_capacity(MAX_WATCH_SUBSCRIBERS);
        for _ in 0..MAX_WATCH_SUBSCRIBERS {
            let sub = state
                .try_subscribe_changes()
                .expect("within subscriber limit");
            active.push(sub);
        }
        assert_eq!(state.active_watch_subscribers(), MAX_WATCH_SUBSCRIBERS);
        assert!(state.try_subscribe_changes().is_none());

        // Dropping one lease immediately releases capacity for a new subscriber.
        active.pop();
        assert_eq!(state.active_watch_subscribers(), MAX_WATCH_SUBSCRIBERS - 1);
        assert!(state.try_subscribe_changes().is_some());
        drop(active);
        assert_eq!(state.active_watch_subscribers(), 0);

        // Persistently lagging stream terminates with ResourceExhausted after threshold.
        let (tx, rx) = broadcast::channel(1);
        let mut stream = watch_changes_stream_bounded(rx, None, 1);

        // Lag #1 -> synthetic SpacesChanged resync (allowed)
        for i in 0..3 {
            let _ = tx.send(LibraryChange::ItemsChanged {
                ids: vec![format!("a-{i}")],
            });
        }
        let first = stream.next().await.expect("first").expect("resync ok");
        assert!(matches!(
            first.change,
            Some(pb::watch_changes_response::Change::SpacesChanged(true))
        ));

        // Lag #2 without draining -> exceeds max_consecutive_lags=1 and returns ResourceExhausted
        for i in 0..3 {
            let _ = tx.send(LibraryChange::ItemsChanged {
                ids: vec![format!("b-{i}")],
            });
        }
        let second = stream.next().await.expect("second");
        assert!(matches!(
            second,
            Err(err) if err.code == ErrorCode::ResourceExhausted
        ));
        assert!(stream.next().await.is_none());
    }
}
