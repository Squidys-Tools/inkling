#![allow(refining_impl_trait, clippy::unused_async_trait_impl)]
//! Thin `ConnectRPC` `pb::LibraryService` trait implementation delegating to modular handlers.

use super::LibraryServiceImpl;
use super::watch::watch_changes_stream_bounded;
use crate::services::convert::authorize_state;
use crate::state::MAX_CONSECUTIVE_WATCH_LAGS;
use connectrpc::{
    ConnectError, ErrorCode, RequestContext, Response, ServiceRequest, ServiceResult, ServiceStream,
};
use futures_util::StreamExt;
use inkling_proto::dev::getinkling::v1 as pb;

impl pb::LibraryService for LibraryServiceImpl {
    async fn get_status(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetStatusRequest>,
    ) -> ServiceResult<pb::GetStatusResponse> {
        self.handle_get_status(ctx).await
    }

    async fn get_kind_counts(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetKindCountsRequest>,
    ) -> ServiceResult<pb::GetKindCountsResponse> {
        self.handle_get_kind_counts(ctx).await
    }

    async fn list_cards(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ListCardsRequest>,
    ) -> ServiceResult<pb::ListCardsResponse> {
        self.handle_list_cards(ctx, request).await
    }

    async fn get_cards_by_id(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::GetCardsByIdRequest>,
    ) -> ServiceResult<pb::GetCardsByIdResponse> {
        self.handle_get_cards_by_id(ctx, request).await
    }

    async fn get_item(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::GetItemRequest>,
    ) -> ServiceResult<pb::GetItemResponse> {
        self.handle_get_item(ctx, request).await
    }

    async fn get_article_html(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::GetArticleHtmlRequest>,
    ) -> ServiceResult<pb::GetArticleHtmlResponse> {
        self.handle_get_article_html(ctx, request).await
    }

    async fn search_items(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SearchItemsRequest>,
    ) -> ServiceResult<pb::SearchItemsResponse> {
        self.handle_search_items(ctx, request).await
    }

    async fn find_similar(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::FindSimilarRequest>,
    ) -> ServiceResult<pb::FindSimilarResponse> {
        self.handle_find_similar(ctx, request).await
    }

    async fn shuffle_cards(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ShuffleCardsRequest>,
    ) -> ServiceResult<pb::ShuffleCardsResponse> {
        self.handle_shuffle_cards(ctx, request).await
    }

    async fn create_note(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::CreateNoteRequest>,
    ) -> ServiceResult<pb::CreateNoteResponse> {
        self.handle_create_note(ctx, request).await
    }

    async fn create_quote(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::CreateQuoteRequest>,
    ) -> ServiceResult<pb::CreateQuoteResponse> {
        self.handle_create_quote(ctx, request).await
    }

    async fn capture_url(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::CaptureUrlRequest>,
    ) -> ServiceResult<pb::CaptureUrlResponse> {
        self.handle_capture_url(ctx, request).await
    }

    async fn save_file(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SaveFileRequest>,
    ) -> ServiceResult<pb::SaveFileResponse> {
        self.handle_save_file(ctx, request).await
    }

    async fn update_item(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::UpdateItemRequest>,
    ) -> ServiceResult<pb::UpdateItemResponse> {
        self.handle_update_item(ctx, request).await
    }

    async fn set_archived(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SetArchivedRequest>,
    ) -> ServiceResult<pb::SetArchivedResponse> {
        self.handle_set_archived(ctx, request).await
    }

    async fn set_archived_many(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SetArchivedManyRequest>,
    ) -> ServiceResult<pb::SetArchivedManyResponse> {
        self.handle_set_archived_many(ctx, request).await
    }

    async fn delete_item(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::DeleteItemRequest>,
    ) -> ServiceResult<pb::DeleteItemResponse> {
        self.handle_delete_item(ctx, request).await
    }

    async fn delete_archived(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::DeleteArchivedRequest>,
    ) -> ServiceResult<pb::DeleteArchivedResponse> {
        self.handle_delete_archived(ctx).await
    }

    async fn list_spaces(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::ListSpacesRequest>,
    ) -> ServiceResult<pb::ListSpacesResponse> {
        self.handle_list_spaces(ctx).await
    }

    async fn create_space(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::CreateSpaceRequest>,
    ) -> ServiceResult<pb::CreateSpaceResponse> {
        self.handle_create_space(ctx, request).await
    }

    async fn update_space(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::UpdateSpaceRequest>,
    ) -> ServiceResult<pb::UpdateSpaceResponse> {
        self.handle_update_space(ctx, request).await
    }

    async fn delete_space(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::DeleteSpaceRequest>,
    ) -> ServiceResult<pb::DeleteSpaceResponse> {
        self.handle_delete_space(ctx, request).await
    }

    async fn restore_space(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::RestoreSpaceRequest>,
    ) -> ServiceResult<pb::RestoreSpaceResponse> {
        self.handle_restore_space(ctx, request).await
    }

    async fn swap_spaces(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SwapSpacesRequest>,
    ) -> ServiceResult<pb::SwapSpacesResponse> {
        self.handle_swap_spaces(ctx, request).await
    }

    async fn add_items_to_space(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::AddItemsToSpaceRequest>,
    ) -> ServiceResult<pb::AddItemsToSpaceResponse> {
        self.handle_add_items_to_space(ctx, request).await
    }

    async fn remove_items_from_space(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::RemoveItemsFromSpaceRequest>,
    ) -> ServiceResult<pb::RemoveItemsFromSpaceResponse> {
        self.handle_remove_items_from_space(ctx, request).await
    }

    async fn list_jobs(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ListJobsRequest>,
    ) -> ServiceResult<pb::ListJobsResponse> {
        self.handle_list_jobs(ctx, request).await
    }

    async fn get_active_jobs(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetActiveJobsRequest>,
    ) -> ServiceResult<pb::GetActiveJobsResponse> {
        self.handle_get_active_jobs(ctx).await
    }

    async fn retry_job(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::RetryJobRequest>,
    ) -> ServiceResult<pb::RetryJobResponse> {
        self.handle_retry_job(ctx, request).await
    }

    async fn get_web_access(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetWebAccessRequest>,
    ) -> ServiceResult<pb::GetWebAccessResponse> {
        self.handle_get_web_access(&ctx)
    }

    async fn set_web_access(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SetWebAccessRequest>,
    ) -> ServiceResult<pb::SetWebAccessResponse> {
        self.handle_set_web_access(&ctx, request)
    }

    async fn reset_web_access(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::ResetWebAccessRequest>,
    ) -> ServiceResult<pb::ResetWebAccessResponse> {
        self.handle_reset_web_access(&ctx)
    }

    async fn get_item_content(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::GetItemContentRequest>,
    ) -> ServiceResult<pb::GetItemContentResponse> {
        self.handle_get_item_content(ctx, request).await
    }

    async fn save_screenshot(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SaveScreenshotRequest>,
    ) -> ServiceResult<pb::SaveScreenshotResponse> {
        self.handle_save_screenshot(ctx, request).await
    }

    async fn get_sample_count(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetSampleCountRequest>,
    ) -> ServiceResult<pb::GetSampleCountResponse> {
        self.handle_get_sample_count(ctx).await
    }

    async fn remove_samples(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::RemoveSamplesRequest>,
    ) -> ServiceResult<pb::RemoveSamplesResponse> {
        self.handle_remove_samples(ctx).await
    }

    async fn list_item_spaces(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ListItemSpacesRequest>,
    ) -> ServiceResult<pb::ListItemSpacesResponse> {
        self.handle_list_item_spaces(ctx, request).await
    }

    async fn list_item_space_exclusions(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ListItemSpaceExclusionsRequest>,
    ) -> ServiceResult<pb::ListItemSpaceExclusionsResponse> {
        self.handle_list_item_space_exclusions(ctx, request).await
    }

    async fn wait_for_idle_jobs(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::WaitForIdleJobsRequest>,
    ) -> ServiceResult<pb::WaitForIdleJobsResponse> {
        self.handle_wait_for_idle_jobs(ctx).await
    }

    async fn run_ocr(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::RunOcrRequest>,
    ) -> ServiceResult<pb::RunOcrResponse> {
        self.handle_run_ocr(ctx, request).await
    }

    async fn export_library(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ExportLibraryRequest>,
    ) -> ServiceResult<pb::ExportLibraryResponse> {
        self.handle_export_library(ctx, request).await
    }

    async fn import_library(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ImportLibraryRequest>,
    ) -> ServiceResult<pb::ImportLibraryResponse> {
        self.handle_import_library(ctx, request).await
    }

    async fn import_links(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ImportLinksRequest>,
    ) -> ServiceResult<pb::ImportLinksResponse> {
        self.handle_import_links(ctx, request).await
    }

    async fn undo_link_import(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::UndoLinkImportRequest>,
    ) -> ServiceResult<pb::UndoLinkImportResponse> {
        self.handle_undo_link_import(ctx, request).await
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
        self.handle_get_library_size(ctx).await
    }

    async fn get_onboarding_completed(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetOnboardingCompletedRequest>,
    ) -> ServiceResult<pb::GetOnboardingCompletedResponse> {
        self.handle_get_onboarding_completed(ctx).await
    }

    async fn complete_onboarding(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::CompleteOnboardingRequest>,
    ) -> ServiceResult<pb::CompleteOnboardingResponse> {
        self.handle_complete_onboarding(ctx).await
    }

    async fn get_agent_access(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetAgentAccessRequest>,
    ) -> ServiceResult<pb::GetAgentAccessResponse> {
        self.handle_get_agent_access(&ctx)
    }

    async fn set_agent_access(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SetAgentAccessRequest>,
    ) -> ServiceResult<pb::SetAgentAccessResponse> {
        self.handle_set_agent_access(ctx, request).await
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
        // Ends with the server: an open stream would otherwise hold up quitting.
        let shutdown = self.state.shutdown.clone().cancelled_owned();
        let changes = watch_changes_stream_bounded(rx, Some(lease), MAX_CONSECUTIVE_WATCH_LAGS);
        Response::ok(
            Box::pin(changes.take_until(shutdown)) as ServiceStream<pb::WatchChangesResponse>
        )
    }
}
