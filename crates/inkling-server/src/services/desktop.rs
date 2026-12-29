#![allow(refining_impl_trait, clippy::unused_async_trait_impl)]
//! Native `ConnectRPC` implementation of `dev.getinkling.v1.DesktopService`.

use crate::deeplink::{DeepLinkFailure, open_deep_link};
use crate::services::convert::{authorize_state, db_err, require_desktop};
use crate::state::AppState;
use buffa::MessageField;
use connectrpc::{
    ConnectError, ErrorCode, RequestContext, Response, ServiceRequest, ServiceResult, ServiceStream,
};
use futures_util::StreamExt;
use inkling_agents_config::{
    AgentMcpTarget, AiApp, AiConnectionOutcome, connected_apps, set_app_connection,
};
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_screenshots::capture::{Choice, Outcome, Region};
use inkling_updater::{ReleaseInfo, UpdateChannel, UpdatePhase, UpdateState};
use std::collections::BTreeMap;
use std::path::PathBuf;
use tokio_stream::wrappers::WatchStream;

#[derive(Debug, Clone)]
pub struct DesktopServiceImpl {
    state: AppState,
}

impl DesktopServiceImpl {
    pub const fn new(state: AppState) -> Self {
        Self { state }
    }

    fn require_desktop_ctx(&self, ctx: &RequestContext, method: &str) -> Result<(), ConnectError> {
        let scope = authorize_state(&self.state, ctx)?;
        require_desktop(scope, method)
    }
}

fn pb_release(info: ReleaseInfo) -> pb::ReleaseSummary {
    pb::ReleaseSummary {
        version: info.version,
        tag_name: info.tag_name,
        notes: info.notes,
        published_at: info.published_at,
        asset_name: info.asset_name,
        asset_size: info.asset_size,
        ..Default::default()
    }
}

fn pb_update_snapshot(st: UpdateState) -> pb::UpdateSnapshot {
    let channel = match st.channel {
        UpdateChannel::Stable => pb::UpdateChannel::UPDATE_CHANNEL_STABLE,
        UpdateChannel::Nightly => pb::UpdateChannel::UPDATE_CHANNEL_NIGHTLY,
    };
    let (status, release, downloaded_bytes, total_bytes, staged_path, error_message) =
        match st.phase {
            UpdatePhase::Idle => (pb::UpdateStatus::UPDATE_STATUS_IDLE, None, 0, 0, None, None),
            UpdatePhase::Checking => (
                pb::UpdateStatus::UPDATE_STATUS_CHECKING,
                None,
                0,
                0,
                None,
                None,
            ),
            UpdatePhase::UpToDate => (
                pb::UpdateStatus::UPDATE_STATUS_UP_TO_DATE,
                None,
                0,
                0,
                None,
                None,
            ),
            UpdatePhase::Available { release } => (
                pb::UpdateStatus::UPDATE_STATUS_AVAILABLE,
                Some(pb_release(release)),
                0,
                0,
                None,
                None,
            ),
            UpdatePhase::Downloading {
                release,
                downloaded_bytes,
                total_bytes,
            } => (
                pb::UpdateStatus::UPDATE_STATUS_DOWNLOADING,
                Some(pb_release(release)),
                downloaded_bytes,
                total_bytes,
                None,
                None,
            ),
            UpdatePhase::Ready {
                release,
                staged_path,
                install_error,
            } => (
                pb::UpdateStatus::UPDATE_STATUS_READY,
                Some(pb_release(release)),
                0,
                0,
                Some(staged_path.to_string_lossy().into_owned()),
                install_error,
            ),
            UpdatePhase::Installing { release } => (
                pb::UpdateStatus::UPDATE_STATUS_INSTALLING,
                Some(pb_release(release)),
                0,
                0,
                None,
                None,
            ),
            UpdatePhase::Error { message, release } => (
                pb::UpdateStatus::UPDATE_STATUS_ERROR,
                release.map(pb_release),
                0,
                0,
                None,
                Some(message),
            ),
        };
    pb::UpdateSnapshot {
        current_version: st.current_version,
        channel: channel.into(),
        automatic_updates: st.automatic_updates,
        status: status.into(),
        release: release.map_or_else(MessageField::none, MessageField::some),
        downloaded_bytes,
        total_bytes,
        staged_path,
        error_message,
        ..Default::default()
    }
}

fn parse_ai_app(raw: &str) -> Option<AiApp> {
    match raw {
        "claude" => Some(AiApp::Claude),
        "claude-code" => Some(AiApp::ClaudeCode),
        "codex" => Some(AiApp::Codex),
        "antigravity" => Some(AiApp::Antigravity),
        "grok" => Some(AiApp::Grok),
        "cursor" => Some(AiApp::Cursor),
        "vscode" => Some(AiApp::Vscode),
        "lmstudio" => Some(AiApp::Lmstudio),
        _ => None,
    }
}

const fn ai_app_name(app: AiApp) -> &'static str {
    match app {
        AiApp::Claude => "claude",
        AiApp::ClaudeCode => "claude-code",
        AiApp::Codex => "codex",
        AiApp::Antigravity => "antigravity",
        AiApp::Grok => "grok",
        AiApp::Cursor => "cursor",
        AiApp::Vscode => "vscode",
        AiApp::Lmstudio => "lmstudio",
    }
}

fn user_home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
}

impl pb::DesktopService for DesktopServiceImpl {
    async fn get_update_state(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetUpdateStateRequest>,
    ) -> ServiceResult<pb::GetUpdateStateResponse> {
        self.require_desktop_ctx(&ctx, "GetUpdateState")?;
        let snapshot = pb_update_snapshot(self.state.updater.state().await);
        Response::ok(pb::GetUpdateStateResponse {
            state: MessageField::some(snapshot),
            ..Default::default()
        })
    }

    async fn check_for_updates(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::CheckForUpdatesRequest>,
    ) -> ServiceResult<pb::CheckForUpdatesResponse> {
        self.require_desktop_ctx(&ctx, "CheckForUpdates")?;
        let snapshot = pb_update_snapshot(self.state.updater.check_now().await);
        self.state.updater.start_automatic_download().await;
        Response::ok(pb::CheckForUpdatesResponse {
            state: MessageField::some(snapshot),
            ..Default::default()
        })
    }

    async fn download_update(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::DownloadUpdateRequest>,
    ) -> ServiceResult<pb::DownloadUpdateResponse> {
        self.require_desktop_ctx(&ctx, "DownloadUpdate")?;
        let _ = self.state.updater.download_available().await;
        let snapshot = pb_update_snapshot(self.state.updater.state().await);
        Response::ok(pb::DownloadUpdateResponse {
            state: MessageField::some(snapshot),
            ..Default::default()
        })
    }

    async fn cancel_update_download(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::CancelUpdateDownloadRequest>,
    ) -> ServiceResult<pb::CancelUpdateDownloadResponse> {
        self.require_desktop_ctx(&ctx, "CancelUpdateDownload")?;
        self.state.updater.cancel_download().await;
        let snapshot = pb_update_snapshot(self.state.updater.state().await);
        Response::ok(pb::CancelUpdateDownloadResponse {
            state: MessageField::some(snapshot),
            ..Default::default()
        })
    }

    async fn install_update(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::InstallUpdateRequest>,
    ) -> ServiceResult<pb::InstallUpdateResponse> {
        self.require_desktop_ctx(&ctx, "InstallUpdate")?;
        let req = request.to_owned_message();
        let snapshot = pb_update_snapshot(self.state.updater.install(&req.version).await);
        Response::ok(pb::InstallUpdateResponse {
            state: MessageField::some(snapshot),
            ..Default::default()
        })
    }

    async fn set_update_channel(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SetUpdateChannelRequest>,
    ) -> ServiceResult<pb::SetUpdateChannelResponse> {
        self.require_desktop_ctx(&ctx, "SetUpdateChannel")?;
        let req = request.to_owned_message();
        let ch = match req.channel.as_known() {
            Some(pb::UpdateChannel::UPDATE_CHANNEL_NIGHTLY) => UpdateChannel::Nightly,
            _ => UpdateChannel::Stable,
        };
        let snapshot = pb_update_snapshot(self.state.updater.set_channel(ch).await);
        Response::ok(pb::SetUpdateChannelResponse {
            state: MessageField::some(snapshot),
            ..Default::default()
        })
    }

    async fn set_automatic_updates(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SetAutomaticUpdatesRequest>,
    ) -> ServiceResult<pb::SetAutomaticUpdatesResponse> {
        self.require_desktop_ctx(&ctx, "SetAutomaticUpdates")?;
        let req = request.to_owned_message();
        let snapshot =
            pb_update_snapshot(self.state.updater.set_automatic_updates(req.enabled).await);
        self.state.updater.start_automatic_download().await;
        Response::ok(pb::SetAutomaticUpdatesResponse {
            state: MessageField::some(snapshot),
            ..Default::default()
        })
    }

    async fn watch_update_state(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::WatchUpdateStateRequest>,
    ) -> ServiceResult<ServiceStream<pb::WatchUpdateStateResponse>> {
        self.require_desktop_ctx(&ctx, "WatchUpdateState")?;
        let rx = self.state.updater.subscribe();
        // Ends with the server: an open stream would otherwise hold up quitting.
        let shutdown = self.state.shutdown.clone().cancelled_owned();
        let stream = WatchStream::new(rx).take_until(shutdown).map(|st| {
            Ok(pb::WatchUpdateStateResponse {
                state: MessageField::some(pb_update_snapshot(st)),
                ..Default::default()
            })
        });
        Response::ok(Box::pin(stream) as ServiceStream<pb::WatchUpdateStateResponse>)
    }

    async fn get_diagnostics_report(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetDiagnosticsReportRequest>,
    ) -> ServiceResult<pb::GetDiagnosticsReportResponse> {
        self.require_desktop_ctx(&ctx, "GetDiagnosticsReport")?;
        Response::ok(pb::GetDiagnosticsReportResponse {
            report: self
                .state
                .diagnostics
                .format_report(env!("CARGO_PKG_VERSION")),
            ..Default::default()
        })
    }

    async fn get_screenshot_settings(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetScreenshotSettingsRequest>,
    ) -> ServiceResult<pb::GetScreenshotSettingsResponse> {
        self.require_desktop_ctx(&ctx, "GetScreenshotSettings")?;
        let cfg = self.state.screenshots.lock().map_or_default(|g| g.clone());
        Response::ok(pb::GetScreenshotSettingsResponse {
            enabled: cfg.enabled,
            directories: cfg
                .directories
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
            ..Default::default()
        })
    }

    async fn set_screenshot_settings(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SetScreenshotSettingsRequest>,
    ) -> ServiceResult<pb::SetScreenshotSettingsResponse> {
        self.require_desktop_ctx(&ctx, "SetScreenshotSettings")?;
        let req = request.to_owned_message();
        let dirs: Vec<PathBuf> = req.directories.iter().map(PathBuf::from).collect();
        if let Ok(mut g) = self.state.screenshots.lock() {
            g.enabled = req.enabled;
            g.directories = dirs;
        }
        Response::ok(pb::SetScreenshotSettingsResponse {
            enabled: req.enabled,
            directories: req.directories,
            ..Default::default()
        })
    }

    async fn list_connected_ai_apps(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::ListConnectedAiAppsRequest>,
    ) -> ServiceResult<pb::ListConnectedAiAppsResponse> {
        self.require_desktop_ctx(&ctx, "ListConnectedAiApps")?;
        let home = user_home_dir();
        let apps = connected_apps(&home)
            .into_iter()
            .map(|a| ai_app_name(a).to_owned())
            .collect();
        Response::ok(pb::ListConnectedAiAppsResponse {
            apps,
            mcp_http_url: self.state.mcp_http_url.clone(),
            ..Default::default()
        })
    }

    async fn set_ai_app_connection(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SetAiAppConnectionRequest>,
    ) -> ServiceResult<pb::SetAiAppConnectionResponse> {
        self.require_desktop_ctx(&ctx, "SetAiAppConnection")?;
        let req = request.to_owned_message();
        let Some(app) = parse_ai_app(&req.app) else {
            return Err(ConnectError::new(
                ErrorCode::InvalidArgument,
                format!("unknown AI app `{}`", req.app),
            ));
        };
        let target = AgentMcpTarget {
            http_url: Some(self.state.mcp_http_url.clone()),
            command: "inkling-command".to_owned(),
            args: vec!["mcp".to_owned()],
            env: BTreeMap::new(),
        };
        let outcome = set_app_connection(app, &user_home_dir(), req.connected, &target)
            .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
        let label = match outcome {
            AiConnectionOutcome::Added => "added",
            AiConnectionOutcome::Removed => "removed",
            AiConnectionOutcome::Missing => "missing",
            AiConnectionOutcome::Unreadable => "unreadable",
        };
        Response::ok(pb::SetAiAppConnectionResponse {
            outcome: label.to_owned(),
            ..Default::default()
        })
    }

    async fn watch_pairing_requests(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::WatchPairingRequestsRequest>,
    ) -> ServiceResult<ServiceStream<pb::WatchPairingRequestsResponse>> {
        self.require_desktop_ctx(&ctx, "WatchPairingRequests")?;
        // End with the server so an open pairing watch stream never blocks graceful shutdown.
        let shutdown = self.state.shutdown.clone().cancelled_owned();
        let stream = WatchStream::new(self.state.extension.watch_pending())
            .take_until(shutdown)
            .map(|pending_id| {
                Ok(pb::WatchPairingRequestsResponse {
                    pending_id,
                    ..Default::default()
                })
            });
        Response::ok(Box::pin(stream) as ServiceStream<pb::WatchPairingRequestsResponse>)
    }

    async fn answer_pairing_request(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::AnswerPairingRequestRequest>,
    ) -> ServiceResult<pb::AnswerPairingRequestResponse> {
        self.require_desktop_ctx(&ctx, "AnswerPairingRequest")?;
        let req = request.to_owned_message();
        let answered = self
            .state
            .extension
            .answer(&req.id, req.allow)
            .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
        Response::ok(pb::AnswerPairingRequestResponse {
            answered,
            ..Default::default()
        })
    }

    async fn disconnect_browsers(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::DisconnectBrowsersRequest>,
    ) -> ServiceResult<pb::DisconnectBrowsersResponse> {
        self.require_desktop_ctx(&ctx, "DisconnectBrowsers")?;
        self.state
            .extension
            .disconnect_all()
            .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
        Response::ok(pb::DisconnectBrowsersResponse::default())
    }

    async fn capture_screen(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::CaptureScreenRequest>,
    ) -> ServiceResult<pb::CaptureScreenResponse> {
        self.require_desktop_ctx(&ctx, "CaptureScreen")?;
        let (status, png) = match self.state.screen.capture().await {
            Outcome::Captured(png) => {
                (pb::ScreenCaptureStatus::SCREEN_CAPTURE_STATUS_CAPTURED, png)
            }
            Outcome::Canceled => (
                pb::ScreenCaptureStatus::SCREEN_CAPTURE_STATUS_CANCELED,
                Vec::new(),
            ),
            Outcome::NeedsPermission => (
                pb::ScreenCaptureStatus::SCREEN_CAPTURE_STATUS_NEEDS_PERMISSION,
                Vec::new(),
            ),
            Outcome::Unavailable => (
                pb::ScreenCaptureStatus::SCREEN_CAPTURE_STATUS_UNAVAILABLE,
                Vec::new(),
            ),
        };
        Response::ok(pb::CaptureScreenResponse {
            status: status.into(),
            png,
            ..Default::default()
        })
    }

    async fn choose_screenshot(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::ChooseScreenshotRequest>,
    ) -> ServiceResult<pb::ChooseScreenshotResponse> {
        self.require_desktop_ctx(&ctx, "ChooseScreenshot")?;
        let req = request.to_owned_message();
        let choice = match (req.kind.as_known(), req.overlay) {
            (Some(pb::ScreenshotChoiceKind::SCREENSHOT_CHOICE_KIND_CANCEL), _) => Choice::Cancel,
            (Some(pb::ScreenshotChoiceKind::SCREENSHOT_CHOICE_KIND_SCREEN), overlay) => {
                Choice::Screen { overlay }
            }
            (Some(pb::ScreenshotChoiceKind::SCREENSHOT_CHOICE_KIND_REGION), Some(overlay)) => {
                Choice::Region {
                    overlay,
                    region: Region {
                        x: req.x,
                        y: req.y,
                        width: req.width,
                        height: req.height,
                        view_width: req.view_width,
                        view_height: req.view_height,
                    },
                }
            }
            _ => {
                return Err(ConnectError::new(
                    ErrorCode::InvalidArgument,
                    "a choice needs a kind, and a region the overlay it was dragged on",
                ));
            }
        };
        Response::ok(pb::ChooseScreenshotResponse {
            accepted: self.state.screen.choose(choice),
            ..Default::default()
        })
    }

    async fn handle_deep_link(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::HandleDeepLinkRequest>,
    ) -> ServiceResult<pb::HandleDeepLinkResponse> {
        self.require_desktop_ctx(&ctx, "HandleDeepLink")?;
        let req = request.to_owned_message();
        let opened = open_deep_link(&self.state, &req.url)
            .await
            .map_err(|e| match e {
                DeepLinkFailure::Link(e) => {
                    ConnectError::new(ErrorCode::InvalidArgument, e.to_string())
                }
                DeepLinkFailure::Save(e) => db_err(e),
            })?;
        Response::ok(pb::HandleDeepLinkResponse {
            action: opened.action.to_owned(),
            item_id: opened.target,
            ..Default::default()
        })
    }
}
