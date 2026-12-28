//! Jobs, backup/import, OCR, onboarding, web/agent access, and metadata handlers.

use super::LibraryServiceImpl;
use crate::services::convert::{
    authorize_state, db_err, file_err, pb_job, pb_web_access, require_desktop, sync_err,
};
use buffa::MessageField;
use connectrpc::{
    ConnectError, ErrorCode, RequestContext, Response, ServiceRequest, ServiceResult,
};
use inkling_jobs::files::{NewFile, save_file};
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_protocol::LibraryChange;

impl LibraryServiceImpl {
    pub(super) async fn handle_list_jobs(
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

    pub(super) async fn handle_get_active_jobs(
        &self,
        ctx: RequestContext,
    ) -> ServiceResult<pb::GetActiveJobsResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let count = self.state.db.active_jobs().await.map_err(db_err)?;
        Response::ok(pb::GetActiveJobsResponse {
            count,
            ..Default::default()
        })
    }

    pub(super) async fn handle_retry_job(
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

    pub(super) fn handle_get_web_access(
        &self,
        ctx: &RequestContext,
    ) -> ServiceResult<pb::GetWebAccessResponse> {
        let scope = authorize_state(&self.state, ctx)?;
        require_desktop(scope, "GetWebAccess")?;
        Response::ok(pb::GetWebAccessResponse {
            state: MessageField::some(pb_web_access(self.state.current_web_access())),
            ..Default::default()
        })
    }

    pub(super) fn handle_set_web_access(
        &self,
        ctx: &RequestContext,
        request: ServiceRequest<'_, pb::SetWebAccessRequest>,
    ) -> ServiceResult<pb::SetWebAccessResponse> {
        let scope = authorize_state(&self.state, ctx)?;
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

    pub(super) fn handle_reset_web_access(
        &self,
        ctx: &RequestContext,
    ) -> ServiceResult<pb::ResetWebAccessResponse> {
        let scope = authorize_state(&self.state, ctx)?;
        require_desktop(scope, "ResetWebAccess")?;
        let _ = self.state.rotate_pairing_token();
        Response::ok(pb::ResetWebAccessResponse {
            state: MessageField::some(pb_web_access(self.state.current_web_access())),
            ..Default::default()
        })
    }

    pub(super) async fn handle_get_item_content(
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

    pub(super) async fn handle_save_screenshot(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SaveScreenshotRequest>,
    ) -> ServiceResult<pb::SaveScreenshotResponse> {
        let scope = authorize_state(&self.state, &ctx)?;
        require_desktop(scope, "SaveScreenshot")?;
        let req = request.to_owned_message();
        let saved = save_file(
            &self.state.db,
            &self.state.paths,
            NewFile {
                name: &req.file_name,
                mime_type: req.mime_type.as_deref(),
                kind: Some("image"),
                bytes: &req.data,
                source_label: Some("Screenshots"),
                sample: false,
            },
        )
        .await
        .map_err(file_err)?;
        self.state.emit_item_changed(&saved.detail.id);
        Response::ok(pb::SaveScreenshotResponse {
            saved: true,
            ..Default::default()
        })
    }

    pub(super) async fn handle_get_sample_count(
        &self,
        ctx: RequestContext,
    ) -> ServiceResult<pb::GetSampleCountResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let count = self.state.db.sample_count().await.map_err(db_err)?;
        Response::ok(pb::GetSampleCountResponse {
            count,
            ..Default::default()
        })
    }

    pub(super) async fn handle_remove_samples(
        &self,
        ctx: RequestContext,
    ) -> ServiceResult<pb::RemoveSamplesResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let deleted_ids = self.state.db.remove_samples().await.map_err(db_err)?;
        self.state.emit_items_removed(&deleted_ids);
        Response::ok(pb::RemoveSamplesResponse {
            deleted_ids,
            ..Default::default()
        })
    }

    pub(super) async fn handle_list_item_spaces(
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

    pub(super) async fn handle_list_item_space_exclusions(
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

    pub(super) async fn handle_wait_for_idle_jobs(
        &self,
        ctx: RequestContext,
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

    pub(super) async fn handle_run_ocr(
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

    pub(super) async fn handle_export_library(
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
            req.timezone_offset_minutes,
        )
        .await
        .map_err(sync_err)?;
        Response::ok(pb::ExportLibraryResponse {
            items: report.items,
            spaces: report.spaces,
            directory: report.directory,
            exported_at: inkling_core::now_millis(),
            asset_files: report.asset_files,
            asset_bytes: report.assets_bytes,
            skipped_assets: report.skipped_assets,
            ..Default::default()
        })
    }

    pub(super) async fn handle_import_library(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ImportLibraryRequest>,
    ) -> ServiceResult<pb::ImportLibraryResponse> {
        let scope = authorize_state(&self.state, &ctx)?;
        require_desktop(scope, "ImportLibrary")?;
        let req = request.to_owned_message();
        let report = inkling_sync::import_library(
            &self.state.db,
            &self.state.paths,
            std::path::Path::new(&req.export_directory),
        )
        .await
        .map_err(sync_err)?;
        self.state.emit(LibraryChange::LibraryReplaced {});
        Response::ok(pb::ImportLibraryResponse {
            imported: report.imported_items,
            skipped: report.skipped_duplicate_items,
            spaces: report.imported_spaces,
            asset_files: report.asset_files,
            ..Default::default()
        })
    }

    pub(super) async fn handle_import_links(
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

    pub(super) async fn handle_undo_link_import(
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

    pub(super) async fn handle_get_last_export(
        &self,
        ctx: RequestContext,
    ) -> ServiceResult<pb::GetLastExportResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let last = inkling_sync::last_export(&self.state.db)
            .await
            .map_err(sync_err)?;
        Response::ok(pb::GetLastExportResponse {
            exported_at: last.as_ref().map(|l| l.exported_at),
            items: last.as_ref().map(|l| l.items),
            ..Default::default()
        })
    }

    pub(super) async fn handle_get_library_size(
        &self,
        ctx: RequestContext,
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

    pub(super) async fn handle_get_onboarding_completed(
        &self,
        ctx: RequestContext,
    ) -> ServiceResult<pb::GetOnboardingCompletedResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        let completed = self.state.db.onboarding_completed().await.map_err(db_err)?;
        Response::ok(pb::GetOnboardingCompletedResponse {
            completed,
            ..Default::default()
        })
    }

    pub(super) async fn handle_complete_onboarding(
        &self,
        ctx: RequestContext,
    ) -> ServiceResult<pb::CompleteOnboardingResponse> {
        let _ = authorize_state(&self.state, &ctx)?;
        self.state.db.complete_onboarding().await.map_err(db_err)?;
        Response::ok(pb::CompleteOnboardingResponse::default())
    }

    pub(super) fn handle_get_agent_access(
        &self,
        ctx: &RequestContext,
    ) -> ServiceResult<pb::GetAgentAccessResponse> {
        let scope = authorize_state(&self.state, ctx)?;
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

    pub(super) async fn handle_set_agent_access(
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
}
