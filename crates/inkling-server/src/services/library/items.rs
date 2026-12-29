//! Item read, search, capture, edit, archive, and delete handlers for `LibraryServiceImpl`.

use super::{
    LibraryServiceImpl, collect_archived_cards_and_ids, convert_cards_to_pb, parse_optional_map,
    validate_batch_ids,
};
use crate::services::convert::{
    authorize_state, db_err, file_err, from_pb_card_scope_owned, from_pb_similarity_by, pb_card,
    pb_item_detail, pb_kind_count, search_err,
};
use buffa::MessageField;
use connectrpc::{
    ConnectError, ErrorCode, RequestContext, Response, ServiceRequest, ServiceResult,
};
use inkling_jobs::files::{NewFile, save_file};
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_protocol::LibraryChange;
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput, UpdateItemInput};
use inkling_search::{SearchOptions, search_library, shuffle, space_page};

impl LibraryServiceImpl {
    pub(super) async fn handle_get_status(
        &self,
        ctx: RequestContext,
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

    pub(super) async fn handle_get_kind_counts(
        &self,
        ctx: RequestContext,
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

    pub(super) async fn handle_list_cards(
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

    pub(super) async fn handle_get_cards_by_id(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::GetCardsByIdRequest>,
    ) -> ServiceResult<pb::GetCardsByIdResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        validate_batch_ids(&req.ids, "ids")?;
        let raw_cards = self.state.db.cards_by_id(&req.ids).await.map_err(db_err)?;
        Response::ok(pb::GetCardsByIdResponse {
            cards: convert_cards_to_pb(raw_cards),
            ..Default::default()
        })
    }

    pub(super) async fn handle_get_item(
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

    pub(super) async fn handle_get_article_html(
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

    pub(super) async fn handle_search_items(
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
        Response::ok(pb::SearchItemsResponse {
            cards: convert_cards_to_pb(raw_cards),
            ..Default::default()
        })
    }

    pub(super) async fn handle_find_similar(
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
        Response::ok(pb::FindSimilarResponse {
            cards: convert_cards_to_pb(raw_cards),
            ..Default::default()
        })
    }

    pub(super) async fn handle_shuffle_cards(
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
        Response::ok(pb::ShuffleCardsResponse {
            cards: convert_cards_to_pb(raw_cards),
            ..Default::default()
        })
    }

    pub(super) async fn handle_create_note(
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

    pub(super) async fn handle_create_quote(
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

    pub(super) async fn handle_capture_url(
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
        // Saving something again can bring it back from the Trash.
        self.state.emit_item_changed(&captured.detail.id);
        Response::ok(pb::CaptureUrlResponse {
            item: MessageField::some(pb_item_detail(captured.detail, false, captured.existing)),
            ..Default::default()
        })
    }

    pub(super) async fn handle_save_file(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SaveFileRequest>,
    ) -> ServiceResult<pb::SaveFileResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let req = request.to_owned_message();
        let created = save_file(
            &self.state.db,
            &self.state.paths,
            NewFile {
                name: &req.file_name,
                mime_type: req.mime_type.as_deref(),
                kind: req.kind.as_deref(),
                bytes: &req.bytes,
                source_label: None,
                sample: req.sample,
            },
        )
        .await
        .map_err(file_err)?;

        self.state.emit_item_changed(&created.detail.id);
        Response::ok(pb::SaveFileResponse {
            item: MessageField::some(pb_item_detail(created.detail, false, created.existing)),
            ..Default::default()
        })
    }

    pub(super) async fn handle_update_item(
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
            .update_item_from_user(UpdateItemInput {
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

    pub(super) async fn handle_set_archived(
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

    pub(super) async fn handle_set_archived_many(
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

    pub(super) async fn handle_delete_item(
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

    pub(super) async fn handle_delete_archived(
        &self,
        ctx: RequestContext,
    ) -> ServiceResult<pb::DeleteArchivedResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let ids = self.state.db.delete_archived().await.map_err(db_err)?;
        self.state.emit_items_removed(&ids);
        Response::ok(pb::DeleteArchivedResponse {
            ids,
            ..Default::default()
        })
    }
}
