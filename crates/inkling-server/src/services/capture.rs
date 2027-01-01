#![allow(refining_impl_trait, clippy::unused_async_trait_impl)]
//! Native `ConnectRPC` implementation of `dev.getinkling.v1.CaptureService`.

use crate::extension::PairingAnswer;
use crate::http::is_extension_origin;
use crate::services::convert::{authorize_capture, db_err};
use crate::state::AppState;
use axum::http::header::ORIGIN;
use buffa::MessageField;
use connectrpc::{
    ConnectError, ErrorCode, RequestContext, Response, ServiceRequest, ServiceResult,
};
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput};
use inkling_protocol::{cut_attribution, cut_quote, cut_title};

#[derive(Debug, Clone)]
pub struct CaptureServiceImpl {
    state: AppState,
}

impl CaptureServiceImpl {
    pub const fn new(state: AppState) -> Self {
        Self { state }
    }

    fn check_auth_and_rate(&self, ctx: &RequestContext) -> Result<(), ConnectError> {
        authorize_capture(&self.state, ctx)?;
        self.check_rate()
    }

    fn check_rate(&self) -> Result<(), ConnectError> {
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

/// Connecting needs no token, so it answers extensions alone: a web page cannot fake this
/// header. The person's answer in the app is what lets the extension in.
fn require_extension(ctx: &RequestContext) -> Result<(), ConnectError> {
    let from_extension = ctx
        .headers()
        .get(ORIGIN)
        .and_then(|v| v.to_str().ok())
        .is_some_and(is_extension_origin);
    if from_extension {
        Ok(())
    } else {
        Err(ConnectError::new(
            ErrorCode::PermissionDenied,
            "only a browser extension can ask to connect",
        ))
    }
}

impl pb::CaptureService for CaptureServiceImpl {
    async fn request_pairing(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::RequestPairingRequest>,
    ) -> ServiceResult<pb::RequestPairingResponse> {
        require_extension(&ctx)?;
        self.check_rate()?;
        let id = self
            .state
            .extension
            .request()
            .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?
            .ok_or_else(|| {
                ConnectError::new(ErrorCode::Aborted, "another request was already waiting")
            })?;
        Response::ok(pb::RequestPairingResponse {
            id,
            ..Default::default()
        })
    }

    async fn poll_pairing(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::PollPairingRequest>,
    ) -> ServiceResult<pb::PollPairingResponse> {
        // Not rate-limited: the extension asks every second for as long as the person takes.
        require_extension(&ctx)?;
        let id = request.to_owned_message().request_id;
        let (status, token) = match self.state.extension.poll(&id) {
            PairingAnswer::Pending => ("pending", None),
            PairingAnswer::Approved(token) => ("approved", Some(token)),
            PairingAnswer::Denied => ("denied", None),
            PairingAnswer::Expired => ("expired", None),
        };
        Response::ok(pb::PollPairingResponse {
            status: status.to_owned(),
            token,
            ..Default::default()
        })
    }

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
        self.state.emit_item_changed(&captured.detail.id);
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
        self.state.emit_item_changed(&created.detail.id);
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
        self.state.emit_item_changed(&captured.detail.id);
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
        self.state.emit_item_changed(&created.detail.id);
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
