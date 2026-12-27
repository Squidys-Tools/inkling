#![allow(refining_impl_trait, clippy::unused_async_trait_impl)]
//! Native `ConnectRPC` implementation of `dev.getinkling.v1.LibraryService`.

use crate::services::convert::{
    authorize, db_err, from_pb_card_scope, from_pb_similarity_by, from_pb_space_color,
    from_pb_space_kind, from_pb_space_query, lib_err, pb_card, pb_change_event, pb_item_detail,
    pb_job, pb_kind_count, pb_space, pb_web_access, require_desktop,
};
use crate::state::AppState;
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
use serde_json::{Map, Value};
use std::fs;
use tokio_stream::wrappers::BroadcastStream;

#[derive(Debug, Clone)]
pub struct LibraryServiceImpl {
    state: AppState,
}

impl LibraryServiceImpl {
    pub fn new(state: AppState) -> Self {
        Self { state }
    }
}

fn parse_optional_map(raw: Option<String>) -> Option<Map<String, Value>> {
    raw.and_then(|s| serde_json::from_str::<Map<String, Value>>(&s).ok())
}

fn sanitize_file_name(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(120)
        .collect();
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let counts = self
            .state
            .db
            .kind_counts()
            .await
            .map_err(db_err)?
            .iter()
            .map(pb_kind_count)
            .collect();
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let req = request.to_owned_message();
        let scope = from_pb_card_scope(req.scope.as_option());
        let page = self
            .state
            .db
            .list_cards(&scope, req.cursor.as_deref(), req.limit)
            .await
            .map_err(db_err)?;
        Response::ok(pb::ListCardsResponse {
            cards: page.cards.into_iter().map(pb_card).collect(),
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let req = request.to_owned_message();
        let cards = self
            .state
            .db
            .cards_by_id(&req.ids)
            .await
            .map_err(db_err)?
            .into_iter()
            .map(pb_card)
            .collect();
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let req = request.to_owned_message();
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let req = request.to_owned_message();
        let cards = self
            .state
            .db
            .search_text(&req.query, req.limit, req.instant)
            .await
            .map_err(db_err)?
            .into_iter()
            .map(pb_card)
            .collect();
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let req = request.to_owned_message();
        let cards = self
            .state
            .db
            .similar_items(&req.id, from_pb_similarity_by(req.by), req.limit)
            .await
            .map_err(db_err)?
            .into_iter()
            .map(pb_card)
            .collect();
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let req = request.to_owned_message();
        let cards = self
            .state
            .db
            .shuffle(req.space_id.as_deref(), req.limit)
            .await
            .map_err(db_err)?
            .into_iter()
            .map(pb_card)
            .collect();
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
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
        self.state.emit(LibraryChange::ItemsChanged {
            ids: vec![created.detail.id.clone()],
        });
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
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
        self.state.emit(LibraryChange::ItemsChanged {
            ids: vec![created.detail.id.clone()],
        });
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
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
            self.state.emit(LibraryChange::ItemsChanged {
                ids: vec![captured.detail.id.clone()],
            });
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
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

        self.state.emit(LibraryChange::ItemsChanged {
            ids: vec![created.detail.id.clone()],
        });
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let req = request.to_owned_message();
        let moved = self
            .state
            .db
            .set_archived_many(&req.ids, req.archived)
            .await
            .map_err(db_err)?;
        let changed: Vec<String> = moved.iter().map(|c| c.id.clone()).collect();
        if !changed.is_empty() {
            self.state
                .emit(LibraryChange::ItemsChanged { ids: changed });
        }
        Response::ok(pb::SetArchivedManyResponse {
            cards: moved.into_iter().map(pb_card).collect(),
            ..Default::default()
        })
    }

    async fn delete_item(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::DeleteItemRequest>,
    ) -> ServiceResult<pb::DeleteItemResponse> {
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let ids = self.state.db.delete_archived().await.map_err(db_err)?;
        if !ids.is_empty() {
            self.state
                .emit(LibraryChange::ItemsRemoved { ids: ids.clone() });
        }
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let spaces = self
            .state
            .db
            .list_spaces()
            .await
            .map_err(db_err)?
            .into_iter()
            .map(pb_space)
            .collect();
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let req = request.to_owned_message();
        let space = self
            .state
            .db
            .create_space(CreateSpaceInput {
                name: req.name,
                color: from_pb_space_color(req.color),
                query: from_pb_space_query(req.query.as_option()),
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let req = request.to_owned_message();
        let space = self
            .state
            .db
            .update_space(UpdateSpaceInput {
                id: req.id,
                name: req.name,
                color: req.color.and_then(from_pb_space_color),
                query: from_pb_space_query(req.query.as_option()),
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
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
        let spaces = self
            .state
            .db
            .restore_space(snap)
            .await
            .map_err(db_err)?
            .into_iter()
            .map(pb_space)
            .collect();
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let req = request.to_owned_message();
        let spaces = self
            .state
            .db
            .swap_spaces(&req.first_id, &req.second_id)
            .await
            .map_err(db_err)?
            .into_iter()
            .map(pb_space)
            .collect();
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let req = request.to_owned_message();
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let req = request.to_owned_message();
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let req = request.to_owned_message();
        let jobs = self
            .state
            .db
            .jobs_for(&req.item_ids)
            .await
            .map_err(db_err)?
            .into_iter()
            .map(pb_job)
            .collect();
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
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
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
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
        let scope = authorize(&self.state.current_pairing_token(), &ctx)?;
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
        let scope = authorize(&self.state.current_pairing_token(), &ctx)?;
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
        let scope = authorize(&self.state.current_pairing_token(), &ctx)?;
        require_desktop(scope, "ResetWebAccess")?;
        let _ = self.state.rotate_pairing_token();
        Response::ok(pb::ResetWebAccessResponse {
            state: MessageField::some(pb_web_access(self.state.current_web_access())),
            ..Default::default()
        })
    }

    async fn watch_changes(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::WatchChangesRequest>,
    ) -> ServiceResult<ServiceStream<pb::WatchChangesResponse>> {
        let _ = authorize(&self.state.current_pairing_token(), &ctx)?;
        let rx = self.state.changes.subscribe();
        let stream = BroadcastStream::new(rx).filter_map(|msg| async move {
            match msg {
                Ok(change) => Some(Ok(pb_change_event(change))),
                Err(_) => None,
            }
        });
        Response::ok(Box::pin(stream) as ServiceStream<pb::WatchChangesResponse>)
    }
}
