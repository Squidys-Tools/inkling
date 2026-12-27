#![allow(refining_impl_trait, clippy::unused_async_trait_impl)]
//! Native `ConnectRPC` implementation of `dev.getinkling.v1.CaptureService`.

use crate::services::convert::{authorize, db_err};
use crate::state::AppState;
use buffa::MessageField;
use connectrpc::{
    ConnectError, ErrorCode, RequestContext, Response, ServiceRequest, ServiceResult,
};
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput};
use inkling_protocol::{LibraryChange, cut_attribution, cut_quote, cut_title};

#[derive(Debug, Clone)]
pub struct CaptureServiceImpl {
    state: AppState,
}

impl CaptureServiceImpl {
    pub fn new(state: AppState) -> Self {
        Self { state }
    }

    fn check_auth_and_rate(&self, ctx: &RequestContext) -> Result<(), ConnectError> {
        let _ = authorize(&self.state.current_pairing_token(), ctx)?;
        let allowed = self
            .state
            .capture_limiter
            .lock()
            .is_ok_and(|mut limiter| limiter.allow());
        if !allowed {
            return Err(ConnectError::new(
                ErrorCode::ResourceExhausted,
                "capture rate limit exceeded",
            ));
        }
        Ok(())
    }
}

impl pb::CaptureService for CaptureServiceImpl {
    async fn capture_page(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::CapturePageRequest>,
    ) -> ServiceResult<pb::CapturePageResponse> {
        self.check_auth_and_rate(&ctx)?;
        let req = request.to_owned_message();
        let captured = self
            .state
            .db
            .capture_url(CaptureUrlInput {
                source_url: req.url,
                capture_source: Some("extension".to_owned()),
                title: Some(cut_title(&req.title)),
            })
            .await
            .map_err(db_err)?;
        self.state.emit(LibraryChange::ItemsChanged {
            ids: vec![captured.detail.id.clone()],
        });
        Response::ok(pb::CapturePageResponse {
            result: MessageField::some(pb::CaptureResult {
                id: captured.detail.id,
                existing: captured.existing,
                ..Default::default()
            }),
            ..Default::default()
        })
    }

    async fn capture_quote(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::CaptureQuoteRequest>,
    ) -> ServiceResult<pb::CaptureQuoteResponse> {
        self.check_auth_and_rate(&ctx)?;
        let req = request.to_owned_message();
        let created = self
            .state
            .db
            .create_quote(CreateQuoteInput {
                body: cut_quote(&req.selection),
                attribution: Some(cut_attribution(&req.attribution)),
                source_url: Some(req.url),
                metadata: None,
                sample: None,
            })
            .await
            .map_err(db_err)?;
        self.state.emit(LibraryChange::ItemsChanged {
            ids: vec![created.detail.id.clone()],
        });
        Response::ok(pb::CaptureQuoteResponse {
            result: MessageField::some(pb::CaptureResult {
                id: created.detail.id,
                existing: false,
                ..Default::default()
            }),
            ..Default::default()
        })
    }

    async fn capture_image(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::CaptureImageRequest>,
    ) -> ServiceResult<pb::CaptureImageResponse> {
        self.check_auth_and_rate(&ctx)?;
        let req = request.to_owned_message();
        let captured = self
            .state
            .db
            .capture_url(CaptureUrlInput {
                source_url: req.image_url,
                capture_source: Some("extension-image".to_owned()),
                title: Some(cut_title(&req.alt)),
            })
            .await
            .map_err(db_err)?;
        self.state.emit(LibraryChange::ItemsChanged {
            ids: vec![captured.detail.id.clone()],
        });
        Response::ok(pb::CaptureImageResponse {
            result: MessageField::some(pb::CaptureResult {
                id: captured.detail.id,
                existing: captured.existing,
                ..Default::default()
            }),
            ..Default::default()
        })
    }

    async fn capture_note(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::CaptureNoteRequest>,
    ) -> ServiceResult<pb::CaptureNoteResponse> {
        self.check_auth_and_rate(&ctx)?;
        let req = request.to_owned_message();
        let created = self
            .state
            .db
            .create_note(CreateNoteInput {
                title: None,
                body: req.text,
                metadata: None,
                sample: None,
            })
            .await
            .map_err(db_err)?;
        self.state.emit(LibraryChange::ItemsChanged {
            ids: vec![created.detail.id.clone()],
        });
        Response::ok(pb::CaptureNoteResponse {
            result: MessageField::some(pb::CaptureResult {
                id: created.detail.id,
                existing: false,
                ..Default::default()
            }),
            ..Default::default()
        })
    }

    async fn report_extension_failures(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ReportExtensionFailuresRequest>,
    ) -> ServiceResult<pb::ReportExtensionFailuresResponse> {
        self.check_auth_and_rate(&ctx)?;
        let req = request.to_owned_message();
        let count = u32::try_from(req.failures.len()).unwrap_or(u32::MAX);
        tracing::info!(
            recorded = count,
            "recorded browser extension capture failures"
        );
        Response::ok(pb::ReportExtensionFailuresResponse {
            recorded: count,
            ..Default::default()
        })
    }
}
