//! Updater state-to-UI mapping and platform install target detection.

use std::path::PathBuf;

use inkling_app_state::{InklingApp, UpdateChannel, UpdateOffer};
use inkling_updater::{
    InstallTarget, Package, UpdateChannel as UpdaterChannel, UpdatePhase, UpdateState,
};

/// Which installed copy this process is. Nothing packages this app for Windows yet.
pub(super) fn install_target() -> Option<InstallTarget> {
    let package = if cfg!(target_os = "macos") {
        Package::MacApp
    } else if cfg!(target_os = "linux") {
        Package::AppImage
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
fn update_view(state: &UpdateState) -> (String, Option<UpdateOffer>) {
    let download = |version: &str| UpdateOffer::Download {
        version: version.to_owned(),
    };
    match &state.phase {
        UpdatePhase::Idle => (format!("inkling v{}", state.current_version), None),
        UpdatePhase::Checking => ("Checking for updates…".to_owned(), None),
        UpdatePhase::UpToDate => (format!("Up to date (v{}).", state.current_version), None),
        UpdatePhase::Available { release } => (
            format!("Update available: v{}", release.version),
            Some(download(&release.version)),
        ),
        UpdatePhase::Downloading {
            release,
            downloaded_bytes,
            total_bytes,
        } => {
            let percent = downloaded_bytes.saturating_mul(100) / (*total_bytes).max(1);
            (
                format!("Downloading v{} · {percent}%", release.version),
                None,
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
            Some(UpdateOffer::Install {
                version: release.version.clone(),
            }),
        ),
        UpdatePhase::Installing { release } => (format!("Installing v{}…", release.version), None),
        UpdatePhase::Error {
            message,
            release: Some(release),
        } => (
            format!("Update download failed: {message}"),
            Some(download(&release.version)),
        ),
        UpdatePhase::Error { message, .. } => (format!("Update check failed: {message}"), None),
    }
}

/// Copies `state` into the settings, answering whether anything on screen changed.
pub(super) fn show_update(app: &mut InklingApp, state: &UpdateState) -> bool {
    let (status, offer) = update_view(state);
    let channel = match state.channel {
        UpdaterChannel::Stable => UpdateChannel::Stable,
        UpdaterChannel::Nightly => UpdateChannel::Beta,
    };
    let settings = &mut app.settings;
    let changed = settings.update_status != status
        || settings.update_offer != offer
        || settings.update_channel != channel
        || settings.automatic_updates != state.automatic_updates;
    settings.update_status = status;
    settings.update_offer = offer;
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
