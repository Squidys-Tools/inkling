//! Updater state-to-UI mapping and platform install target detection.

use std::path::PathBuf;

use inkling_app_state::{InklingApp, UpdateChannel, UpdateNotice, UpdateStage};
use inkling_updater::{
    InstallTarget, Package, UpdateChannel as UpdaterChannel, UpdatePhase, UpdateState,
};

/// Which installed copy this process is.
pub(super) fn install_target() -> Option<InstallTarget> {
    let package = if cfg!(target_os = "macos") {
        Package::MacApp
    } else if cfg!(target_os = "linux") {
        Package::AppImage
    } else if cfg!(windows) {
        Package::Nsis
    } else {
        return None;
    };
    let env_path = |name| std::env::var_os(name).map(PathBuf::from);
    InstallTarget::detect(
        Some(package),
        &std::env::current_exe().ok()?,
        env_path("APPIMAGE").as_deref(),
        env_path("APPDIR").as_deref(),
    )
}

/// What the Updates tab says, and what it offers to do.
fn update_view(state: &UpdateState) -> (String, Option<UpdateNotice>) {
    let notice = |version: &str, stage| {
        Some(UpdateNotice {
            version: version.to_owned(),
            stage,
        })
    };
    match &state.phase {
        UpdatePhase::Idle => (format!("inkling v{}", state.current_version), None),
        UpdatePhase::Checking => ("Checking for updates…".to_owned(), None),
        UpdatePhase::UpToDate => (format!("Up to date (v{}).", state.current_version), None),
        // Nothing is offered that this copy could not then do.
        UpdatePhase::Available { release } if !state.can_install => (
            format!(
                "Update available: v{}. Get it from getinkling.dev.",
                release.version
            ),
            None,
        ),
        UpdatePhase::Available { release } => (
            format!("Update available: v{}", release.version),
            notice(&release.version, UpdateStage::Available),
        ),
        UpdatePhase::Downloading {
            release,
            downloaded_bytes,
            total_bytes,
        } => {
            let percent = downloaded_bytes.saturating_mul(100) / (*total_bytes).max(1);
            let percent = u8::try_from(percent.min(100)).unwrap_or(100);
            let status = if percent == 100 {
                format!("Verifying v{}…", release.version)
            } else {
                format!("Downloading v{} · {percent}%", release.version)
            };
            (
                status,
                notice(&release.version, UpdateStage::Downloading { percent }),
            )
        }
        UpdatePhase::Ready {
            release,
            install_error,
            ..
        } => (
            install_error.clone().unwrap_or_else(|| {
                format!("v{} downloaded and ready to install.", release.version)
            }),
            notice(
                &release.version,
                UpdateStage::Ready {
                    failed: install_error.is_some(),
                },
            ),
        ),
        UpdatePhase::Installing { release } => (
            format!("Installing v{}…", release.version),
            notice(&release.version, UpdateStage::Installing),
        ),
        UpdatePhase::Error {
            message,
            release: Some(release),
        } => (
            format!("Update download failed: {message}"),
            notice(&release.version, UpdateStage::Failed),
        ),
        UpdatePhase::Error { message, .. } => (format!("Update check failed: {message}"), None),
    }
}

/// Copies `state` into the settings, answering whether anything on screen changed.
pub(super) fn show_update(app: &mut InklingApp, state: &UpdateState) -> bool {
    let (status, update) = update_view(state);
    let channel = match state.channel {
        UpdaterChannel::Stable => UpdateChannel::Stable,
        UpdaterChannel::Nightly => UpdateChannel::Beta,
    };
    let settings = &mut app.settings;
    let changed = settings.update_status != status
        || settings.update != update
        || settings.update_missed != state.missed_install
        || settings.update_channel != channel
        || settings.automatic_updates != state.automatic_updates;
    settings.update_status = status;
    settings.update = update;
    settings.update_missed.clone_from(&state.missed_install);
    settings.update_channel = channel;
    settings.automatic_updates = state.automatic_updates;
    changed
}

pub(super) const fn updater_channel(channel: UpdateChannel) -> UpdaterChannel {
    match channel {
        UpdateChannel::Stable => UpdaterChannel::Stable,
        UpdateChannel::Beta => UpdaterChannel::Nightly,
    }
}
