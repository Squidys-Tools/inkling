//! Space CRUD, restore, reorder, and membership handlers for `LibraryServiceImpl`.

use super::{LibraryServiceImpl, validate_batch_ids};
use crate::services::convert::{authorize_state, db_err, from_pb_space_color, pb_space, pb_spaces};
use buffa::MessageField;
use connectrpc::{
    ConnectError, ErrorCode, RequestContext, Response, ServiceRequest, ServiceResult,
};
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_protocol::LibraryChange;
use inkling_protocol::rpc::{CreateSpaceInput, UpdateSpaceInput};

impl LibraryServiceImpl {
    pub(super) async fn handle_list_spaces(
        &self,
        ctx: RequestContext,
    ) -> ServiceResult<pb::ListSpacesResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let raw_spaces = self.state.db.list_spaces().await.map_err(db_err)?;
        Response::ok(pb::ListSpacesResponse {
            spaces: pb_spaces(raw_spaces),
            ..Default::default()
        })
    }

    pub(super) async fn handle_create_space(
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
        // Made as an empty Space instead, it would never show what was asked for.
        if req.kind.as_known() == Some(pb::SpaceKind::SPACE_KIND_SMART) {
            return Err(ConnectError::new(
                ErrorCode::InvalidArgument,
                "a space can no longer be a saved search",
            ));
        }
        let space = self
            .state
            .db
            .create_space(CreateSpaceInput {
                name: req.name,
                color: from_pb_space_color(req.color),
            })
            .await
            .map_err(db_err)?;
        self.state.emit(LibraryChange::SpacesChanged {});
        Response::ok(pb::CreateSpaceResponse {
            space: MessageField::some(pb_space(space)),
            ..Default::default()
        })
    }

    pub(super) async fn handle_update_space(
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

    pub(super) async fn handle_delete_space(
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

    pub(super) async fn handle_restore_space(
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
        self.state.emit(LibraryChange::SpacesChanged {});
        Response::ok(pb::RestoreSpaceResponse {
            spaces: pb_spaces(raw_spaces),
            ..Default::default()
        })
    }

    pub(super) async fn handle_swap_spaces(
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
        self.state.emit(LibraryChange::SpacesChanged {});
        Response::ok(pb::SwapSpacesResponse {
            spaces: pb_spaces(raw_spaces),
            ..Default::default()
        })
    }

    pub(super) async fn handle_add_items_to_space(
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

    pub(super) async fn handle_remove_items_from_space(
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
}
