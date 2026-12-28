#![allow(refining_impl_trait, clippy::unused_async_trait_impl)]
//! Native `ConnectRPC` implementation of `dev.getinkling.v1.DesktopService`.

use crate::services::convert::{authorize_state, require_desktop};
use crate::state::AppState;
use buffa::MessageField;
use connectrpc::{
    ConnectError, ErrorCode, RequestContext, Response, ServiceRequest, ServiceResult, ServiceStream,
};
use futures_util::StreamExt;
use inkling_agents_config::{
    AgentMcpTarget, AiApp, AiConnectionOutcome, connected_apps, set_app_connection,
};
use inkling_deeplink::{DeepLinkIntent, parse_deeplink};
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput};
use inkling_updater::{ReleaseInfo, UpdateChannel, UpdatePhase, UpdateState};
use std::collections::BTreeMap;
use std::path::PathBuf;
use tokio_stream::wrappers::WatchStream;

#[derive(Debug, Clone)]
pub struct DesktopServiceImpl {
    state: AppState,
}

impl DesktopServiceImpl {
    pub fn new(state: AppState) -> Self {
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

fn ai_app_name(app: AiApp) -> &'static str {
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

    async fn get_remote_access(
        &self,
        ctx: RequestContext,
        _request: ServiceRequest<'_, pb::GetRemoteAccessRequest>,
    ) -> ServiceResult<pb::GetRemoteAccessResponse> {
        self.require_desktop_ctx(&ctx, "GetRemoteAccess")?;
        let st = self.state.remote.state().await;
        Response::ok(pb::GetRemoteAccessResponse {
            web_enabled: st.web_enabled,
            remote_enabled: st.remote_enabled,
            signaling_url: st.signaling_url,
            pairing_url: st.pairing_url,
            ..Default::default()
        })
    }

    async fn set_remote_access(
        &self,
        ctx: RequestContext,
        request: ServiceRequest<'_, pb::SetRemoteAccessRequest>,
    ) -> ServiceResult<pb::SetRemoteAccessResponse> {
        self.require_desktop_ctx(&ctx, "SetRemoteAccess")?;
        let req = request.to_owned_message();
        let st = self
            .state
            .remote
            .set_remote(req.enabled, req.signaling_url)
            .await;
        Response::ok(pb::SetRemoteAccessResponse {
            web_enabled: st.web_enabled,
            remote_enabled: st.remote_enabled,
            signaling_url: st.signaling_url,
            pairing_url: st.pairing_url,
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
        let intent = parse_deeplink(&req.url)
            .map_err(|e| ConnectError::new(ErrorCode::InvalidArgument, e.to_string()))?;
        match intent {
            DeepLinkIntent::SaveUrl { url, title } => {
                let saved = self
                    .state
                    .db
                    .capture_url(CaptureUrlInput {
                        source_url: url,
                        capture_source: Some("deeplink".to_owned()),
                        title,
                    })
                    .await
                    .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
                self.state.emit_item_changed(&saved.detail.id);
                Response::ok(pb::HandleDeepLinkResponse {
                    action: "save-url".to_owned(),
                    item_id: Some(saved.detail.id),
                    ..Default::default()
                })
            }
            DeepLinkIntent::SaveNote { title, body } => {
                let saved = self
                    .state
                    .db
                    .create_note(CreateNoteInput {
                        title,
                        body,
                        metadata: None,
                        sample: Some(false),
                    })
                    .await
                    .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
                self.state.emit_item_changed(&saved.detail.id);
                Response::ok(pb::HandleDeepLinkResponse {
                    action: "save-note".to_owned(),
                    item_id: Some(saved.detail.id),
                    ..Default::default()
                })
            }
            DeepLinkIntent::SaveQuote {
                body,
                attribution,
                source_url,
            } => {
                let saved = self
                    .state
                    .db
                    .create_quote(CreateQuoteInput {
                        body,
                        attribution,
                        source_url,
                        metadata: None,
                        sample: Some(false),
                    })
                    .await
                    .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
                self.state.emit_item_changed(&saved.detail.id);
                Response::ok(pb::HandleDeepLinkResponse {
                    action: "save-quote".to_owned(),
                    item_id: Some(saved.detail.id),
                    ..Default::default()
                })
            }
            DeepLinkIntent::OpenItem { item_id } => Response::ok(pb::HandleDeepLinkResponse {
                action: "open-item".to_owned(),
                item_id: Some(item_id),
                ..Default::default()
            }),
            DeepLinkIntent::OpenSpace { space_id } => Response::ok(pb::HandleDeepLinkResponse {
                action: "open-space".to_owned(),
                item_id: Some(space_id),
                ..Default::default()
            }),
            DeepLinkIntent::FocusSearch { query } => Response::ok(pb::HandleDeepLinkResponse {
                action: "focus-search".to_owned(),
                item_id: query,
                ..Default::default()
            }),
        }
    }
}
