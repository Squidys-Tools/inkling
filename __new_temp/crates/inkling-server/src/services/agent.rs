#![allow(refining_impl_trait, clippy::unused_async_trait_impl)]
//! Native `ConnectRPC` implementation of `dev.getinkling.v1.AgentService`.

use crate::services::convert::{authorize, db_err, pb_item_kind};
use crate::state::AppState;
use connectrpc::{
    ConnectError, ErrorCode, RequestContext, Response, ServiceRequest, ServiceResult,
};
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput};
use inkling_protocol::{AGENT_PAGE_LIMIT, ItemKind, LibraryChange, SpaceKind};

#[derive(Debug, Clone)]
pub struct AgentServiceImpl {
    state: AppState,
}

impl AgentServiceImpl {
    pub fn new(state: AppState) -> Self {
        Self { state }
    }

    fn require_read(&self, ctx: &RequestContext) -> Result<(), ConnectError> {
        let _ = authorize(&self.state.current_pairing_token(), ctx)?;
        let access = self
            .state
            .agent_access
            .lock()
            .map_or_default(|guard| *guard);
        if !access.read {
            return Err(ConnectError::new(
                ErrorCode::PermissionDenied,
                "agent read access is turned off in Settings",
            ));
        }
        Ok(())
    }

    fn require_save(&self, ctx: &RequestContext) -> Result<(), ConnectError> {
        let _ = authorize(&self.state.current_pairing_token(), ctx)?;
        let access = self
            .state
            .agent_access
            .lock()
            .map_or_default(|guard| *guard);
        if !access.save {
            return Err(ConnectError::new(
                ErrorCode::PermissionDenied,
                "agent save access is turned off in Settings",
            ));
        }
        Ok(())
    }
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
        let cards = self
            .state
            .db
            .search_text(&req.query, limit, false)
            .await
            .map_err(db_err)?;
        let items = cards
            .into_iter()
            .map(|c| pb::AgentItemSummary {
                id: c.id,
                kind: pb_item_kind(ItemKind::parse(&c.kind).unwrap_or(ItemKind::Article)),
                title: c.title.unwrap_or_default(),
                url: c.source_url,
                excerpt: c.description.unwrap_or_default(),
                saved_at: c.created_at,
                ..Default::default()
            })
            .collect();
        Response::ok(pb::AgentSearchResponse {
            items,
            ..Default::default()
        })
    }

    async fn agent_list_spaces(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::AgentListSpacesRequest>,
    ) -> ServiceResult<pb::AgentListSpacesResponse> {
        self.require_read(&ctx)?;
        let spaces = self
            .state
            .db
            .list_spaces()
            .await
            .map_err(db_err)?
            .into_iter()
            .map(|s| pb::AgentSpace {
                id: s.id,
                name: s.name,
                smart: s.kind == SpaceKind::Smart,
                item_count: s.item_count,
                ..Default::default()
            })
            .collect();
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
        self.state.emit(LibraryChange::ItemsChanged {
            ids: vec![saved.detail.id.clone()],
        });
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
        self.state.emit(LibraryChange::ItemsChanged {
            ids: vec![saved.detail.id.clone()],
        });
        Response::ok(pb::AgentSaveNoteResponse {
            id: saved.detail.id,
            status: "created".to_owned(),
            ..Default::default()
        })
    }
}
