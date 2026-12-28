#![allow(refining_impl_trait, clippy::unused_async_trait_impl)]
//! Native `ConnectRPC` implementation of `dev.getinkling.v1.AgentService` (100% parity).

use crate::services::convert::{authorize_state, db_err, pb_item_kind, search_err};
use crate::state::AppState;
use connectrpc::{
    ConnectError, ErrorCode, RequestContext, Response, ServiceRequest, ServiceResult,
};
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput};
use inkling_protocol::{AGENT_PAGE_LIMIT, AGENT_TEXT_PAGE, CardScope, ItemKind, SpaceKind};
use inkling_search::{SearchOptions, search_library, space_page};

#[derive(Debug, Clone)]
pub struct AgentServiceImpl {
    state: AppState,
}

impl AgentServiceImpl {
    pub fn new(state: AppState) -> Self {
        Self { state }
    }

    fn require_read(&self, ctx: &RequestContext) -> Result<(), ConnectError> {
        let _ = authorize_state(&self.state, ctx)?;
        let access = self.state.current_agent_access();
        if !access.read {
            return Err(ConnectError::new(
                ErrorCode::PermissionDenied,
                "agent read access is turned off in Settings",
            ));
        }
        Ok(())
    }

    fn require_save(&self, ctx: &RequestContext) -> Result<(), ConnectError> {
        let _ = authorize_state(&self.state, ctx)?;
        let access = self.state.current_agent_access();
        if !access.save {
            return Err(ConnectError::new(
                ErrorCode::PermissionDenied,
                "agent save access is turned off in Settings",
            ));
        }
        Ok(())
    }
}

fn card_to_agent_summary(c: inkling_protocol::LibraryCard) -> pb::AgentItemSummary {
    pb::AgentItemSummary {
        id: c.id,
        kind: pb_item_kind(ItemKind::parse(&c.kind).unwrap_or(ItemKind::Article)),
        title: c.title.unwrap_or_default(),
        url: c.source_url,
        excerpt: c.description.unwrap_or_default(),
        saved_at: c.created_at,
        ..Default::default()
    }
}

fn convert_cards_to_agent_summaries(
    cards: Vec<inkling_protocol::LibraryCard>,
) -> Vec<pb::AgentItemSummary> {
    let mut out = Vec::with_capacity(cards.len());
    for card in cards {
        out.push(card_to_agent_summary(card));
    }
    out
}

fn slice_text_page(
    body: &str,
    requested_offset: usize,
    page_size: usize,
) -> (String, usize, usize, Option<u32>) {
    let mut start_byte = body.len();
    let mut end_byte = body.len();
    let mut total_chars = 0_usize;
    let end_char = requested_offset.saturating_add(page_size);

    for (byte_idx, _) in body.char_indices() {
        if total_chars == requested_offset {
            start_byte = byte_idx;
        }
        if total_chars == end_char {
            end_byte = byte_idx;
        }
        total_chars += 1;
    }

    let offset = requested_offset.min(total_chars);
    let text = if start_byte < end_byte {
        body[start_byte..end_byte].to_owned()
    } else {
        String::new()
    };
    let next_text_offset = (offset.saturating_add(page_size) < total_chars)
        .then(|| u32::try_from(offset.saturating_add(page_size)).unwrap_or(u32::MAX));
    (text, offset, total_chars, next_text_offset)
}

impl pb::AgentService for AgentServiceImpl {
    async fn agent_search(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::AgentSearchRequest>,
    ) -> ServiceResult<pb::AgentSearchResponse> {
        self.require_read(&ctx)?;
        let req = request.to_owned_message();
        let limit = req.limit.unwrap_or(20).min(AGENT_PAGE_LIMIT);
        let cards = search_library(
            &self.state.db,
            Some(&self.state.embedder),
            &req.query,
            &SearchOptions {
                limit,
                semantic: true,
                instant: false,
            },
        )
        .await
        .map_err(search_err)?;
        let items = convert_cards_to_agent_summaries(cards);
        Response::ok(pb::AgentSearchResponse {
            items,
            ..Default::default()
        })
    }

    async fn agent_list(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::AgentListRequest>,
    ) -> ServiceResult<pb::AgentListResponse> {
        self.require_read(&ctx)?;
        let req = request.to_owned_message();
        let limit = req.limit.unwrap_or(20).min(AGENT_PAGE_LIMIT);
        let scope = match req.space_id {
            Some(space_id) => CardScope::Space { space_id },
            None => CardScope::Active {},
        };
        let page = space_page(
            &self.state.db,
            Some(&self.state.embedder),
            &scope,
            req.cursor.as_deref(),
            limit,
        )
        .await
        .map_err(search_err)?;
        Response::ok(pb::AgentListResponse {
            items: convert_cards_to_agent_summaries(page.cards),
            next: page.next,
            ..Default::default()
        })
    }

    async fn agent_get_item(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::AgentGetItemRequest>,
    ) -> ServiceResult<pb::AgentGetItemResponse> {
        self.require_read(&ctx)?;
        let req = request.to_owned_message();
        let Some(item) = self.state.db.get_item(&req.id).await.map_err(db_err)? else {
            return Err(ConnectError::new(ErrorCode::NotFound, "item not found"));
        };
        let spaces = self.state.db.item_spaces(&req.id).await.map_err(db_err)?;
        let page_size = usize::try_from(AGENT_TEXT_PAGE).unwrap_or(20_000);
        let requested_offset = usize::try_from(req.text_offset.unwrap_or(0)).unwrap_or(0);
        let (text, offset, total_chars, next_text_offset) =
            slice_text_page(&item.detail.body, requested_offset, page_size);
        let file_name = item.detail.local_asset_path.as_deref().and_then(|p| {
            std::path::Path::new(p)
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_owned)
        });
        Response::ok(pb::AgentGetItemResponse {
            id: item.detail.id,
            kind: pb_item_kind(ItemKind::parse(&item.detail.kind).unwrap_or(ItemKind::Article)),
            title: item.detail.title.unwrap_or_default(),
            url: item.detail.source_url,
            excerpt: item.detail.description.unwrap_or_default(),
            saved_at: item.detail.created_at,
            note: item.detail.note,
            text,
            text_offset: u32::try_from(offset).unwrap_or(u32::MAX),
            text_length: u32::try_from(total_chars).unwrap_or(u32::MAX),
            next_text_offset,
            attribution: None,
            spaces,
            file_name,
            has_image: item.detail.thumbnail_path.is_some(),
            ..Default::default()
        })
    }

    async fn agent_get_image(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::AgentGetImageRequest>,
    ) -> ServiceResult<pb::AgentGetImageResponse> {
        self.require_read(&ctx)?;
        let req = request.to_owned_message();
        let Some(item) = self.state.db.get_item(&req.id).await.map_err(db_err)? else {
            return Err(ConnectError::new(ErrorCode::NotFound, "item not found"));
        };
        let Some(rel) = item.detail.thumbnail_path else {
            return Err(ConnectError::new(
                ErrorCode::NotFound,
                "item has no thumbnail image",
            ));
        };
        let resolved = self
            .state
            .paths
            .resolve_existing_asset(&rel)
            .map_err(|e| ConnectError::new(ErrorCode::NotFound, e.to_string()))?;
        let data = tokio::fs::read(&resolved)
            .await
            .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
        let file_name = resolved
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("thumb.png")
            .to_owned();
        Response::ok(pb::AgentGetImageResponse {
            file_name,
            mime_type: "image/png".to_owned(),
            data,
            ..Default::default()
        })
    }

    async fn agent_get_file(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::AgentGetFileRequest>,
    ) -> ServiceResult<pb::AgentGetFileResponse> {
        self.require_read(&ctx)?;
        let req = request.to_owned_message();
        let Some(item) = self.state.db.get_item(&req.id).await.map_err(db_err)? else {
            return Err(ConnectError::new(ErrorCode::NotFound, "item not found"));
        };
        let Some(rel) = item.detail.local_asset_path else {
            return Err(ConnectError::new(
                ErrorCode::NotFound,
                "item has no local file",
            ));
        };
        let resolved = self
            .state
            .paths
            .resolve_existing_asset(&rel)
            .map_err(|e| ConnectError::new(ErrorCode::NotFound, e.to_string()))?;
        let data = tokio::fs::read(&resolved)
            .await
            .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
        let file_name = resolved
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("asset.bin")
            .to_owned();
        Response::ok(pb::AgentGetFileResponse {
            file_name,
            mime_type: "application/octet-stream".to_owned(),
            data,
            ..Default::default()
        })
    }

    async fn agent_list_spaces(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::AgentListSpacesRequest>,
    ) -> ServiceResult<pb::AgentListSpacesResponse> {
        self.require_read(&ctx)?;
        let raw_spaces = self.state.db.list_spaces().await.map_err(db_err)?;
        let mut spaces = Vec::with_capacity(raw_spaces.len());
        for s in raw_spaces {
            spaces.push(pb::AgentSpace {
                id: s.id,
                name: s.name,
                smart: s.kind == SpaceKind::Smart,
                item_count: s.item_count,
                ..Default::default()
            });
        }
        Response::ok(pb::AgentListSpacesResponse {
            spaces,
            ..Default::default()
        })
    }

    async fn agent_save_link(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::AgentSaveLinkRequest>,
    ) -> ServiceResult<pb::AgentSaveLinkResponse> {
        self.require_save(&ctx)?;
        let req = request.to_owned_message();
        let saved = self
            .state
            .db
            .capture_url(CaptureUrlInput {
                source_url: req.url,
                capture_source: Some("agent".to_owned()),
                title: req.title,
            })
            .await
            .map_err(db_err)?;
        self.state.emit_item_changed(&saved.detail.id);
        Response::ok(pb::AgentSaveLinkResponse {
            id: saved.detail.id,
            status: if saved.existing {
                "existing".to_owned()
            } else {
                "created".to_owned()
            },
            ..Default::default()
        })
    }

    async fn agent_save_note(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::AgentSaveNoteRequest>,
    ) -> ServiceResult<pb::AgentSaveNoteResponse> {
        self.require_save(&ctx)?;
        let req = request.to_owned_message();
        let saved = self
            .state
            .db
            .create_note(CreateNoteInput {
                title: req.title,
                body: req.text,
                metadata: None,
                sample: None,
            })
            .await
            .map_err(db_err)?;
        self.state.emit_item_changed(&saved.detail.id);
        Response::ok(pb::AgentSaveNoteResponse {
            id: saved.detail.id,
            status: "created".to_owned(),
            ..Default::default()
        })
    }

    async fn agent_save_quote(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::AgentSaveQuoteRequest>,
    ) -> ServiceResult<pb::AgentSaveQuoteResponse> {
        self.require_save(&ctx)?;
        let req = request.to_owned_message();
        let saved = self
            .state
            .db
            .create_quote(CreateQuoteInput {
                body: req.text,
                attribution: req.attribution,
                source_url: req.url,
                metadata: None,
                sample: None,
            })
            .await
            .map_err(db_err)?;
        self.state.emit_item_changed(&saved.detail.id);
        Response::ok(pb::AgentSaveQuoteResponse {
            id: saved.detail.id,
            status: "created".to_owned(),
            ..Default::default()
        })
    }

    async fn agent_save_file(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::AgentSaveFileRequest>,
    ) -> ServiceResult<pb::AgentSaveFileResponse> {
        self.require_save(&ctx)?;
        let req = request.to_owned_message();
        let saved = self
            .state
            .db
            .create_note(CreateNoteInput {
                title: Some(req.file_name.clone()),
                body: String::new(),
                metadata: None,
                sample: None,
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
            .unwrap_or("file.bin");
        tokio::fs::write(dir.join(safe), &req.data)
            .await
            .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
        self.state.emit_item_changed(&saved.detail.id);
        Response::ok(pb::AgentSaveFileResponse {
            id: saved.detail.id,
            status: "created".to_owned(),
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_utf8_text_pages_in_single_pass() {
        let body = "αβγδεζηθ";
        let (p0, off0, total0, next0) = slice_text_page(body, 0, 3);
        assert_eq!(p0, "αβγ");
        assert_eq!(off0, 0);
        assert_eq!(total0, 8);
        assert_eq!(next0, Some(3));

        let (p1, off1, total1, next1) = slice_text_page(body, 6, 3);
        assert_eq!(p1, "ηθ");
        assert_eq!(off1, 6);
        assert_eq!(total1, 8);
        assert_eq!(next1, None);

        let (p2, off2, total2, next2) = slice_text_page(body, 99, 3);
        assert_eq!(p2, "");
        assert_eq!(off2, 8);
        assert_eq!(total2, 8);
        assert_eq!(next2, None);
    }
}
