use crate::controller::url_guard::{pick_newer_release, validate_update_url};
use crate::github::{
    GithubRelease, ReleaseManifest, parse_release_version, select_best_update, select_from_manifest,
};
use crate::install::{AfterExit, InstallTarget};
use crate::model::{ReleaseInfo, UpdateChannel, UpdateError, UpdatePhase, UpdateState};
use crate::platform::TargetPlatform;
use reqwest::{Client, StatusCode, header, redirect};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Mutex, RwLock, watch};

/// Primary download CDN base hosting `{latest,nightly}/manifest.json` and release assets.
pub const DEFAULT_DL_BASE: &str = "https://dl.getinkling.dev";
/// Default GitHub repository polled as fallback for releases.
pub const DEFAULT_GITHUB_REPO: &str = "getinkling/inkling";
/// Default periodic check cadence (4 hours).
pub const DEFAULT_CHECK_INTERVAL: Duration = Duration::from_hours(4);
/// A whole feed request. A download has no overall limit, only one on silence.
const FEED_TIMEOUT: Duration = Duration::from_secs(30);

/// What `updates.json` keeps from one launch to the next.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    automatic_updates: bool,
    /// The version the last install set out to put in place.
    installing: Option<String>,
}

#[derive(Debug, Default)]
pub(super) struct ManifestCache {
    pub(super) channel: Option<UpdateChannel>,
    pub(super) etag: Option<String>,
    pub(super) release: Option<ReleaseInfo>,
}

/// Stateful, scheduled updater controller backed by `dl.getinkling.dev` with GitHub Releases fallback.
#[derive(Debug)]
pub struct UpdateController {
    pub(super) dl_base: Option<String>,
    pub(super) api_base: String,
    pub(super) repo: String,
    pub(super) staging_dir: PathBuf,
    pub(super) platform: TargetPlatform,
    pub(super) allow_loopback_http: bool,
    pub(super) client: Client,
    pub(super) state: Arc<RwLock<UpdateState>>,
    pub(super) tx: watch::Sender<UpdateState>,
    pub(super) cancel_download: Arc<Mutex<Option<watch::Sender<bool>>>>,
    pub(super) manifest_cache: Arc<Mutex<ManifestCache>>,
    pub(super) install_target: Option<InstallTarget>,
    preferences: Option<PathBuf>,
    installing: std::sync::Mutex<Option<String>>,
    /// Held by whichever of check, download or install is running.
    pub(super) operation: Mutex<()>,
    pub(super) quit: watch::Sender<bool>,
    pub(super) after_exit: std::sync::Mutex<Option<AfterExit>>,
}

impl UpdateController {
    /// Creates a new updater controller targeting `dl.getinkling.dev` with fallback to `getinkling/inkling`.
    #[must_use]
    pub fn new(current_version: impl Into<String>, staging_dir: PathBuf) -> Self {
        Self::build(
            Some(DEFAULT_DL_BASE.to_owned()),
            "https://api.github.com".to_owned(),
            DEFAULT_GITHUB_REPO.to_owned(),
            current_version.into(),
            staging_dir,
            TargetPlatform::current(),
            false,
        )
    }

    /// Creates a controller with a custom GitHub API base URL (disabling the primary manifest feed).
    /// Plaintext loopback HTTP (`127.0.0.1` / `localhost` / `[::1]`) is only permitted under `#[cfg(test)]`.
    #[must_use]
    pub fn with_endpoint(
        api_base: impl Into<String>,
        repo: impl Into<String>,
        current_version: String,
        staging_dir: PathBuf,
        platform: TargetPlatform,
    ) -> Self {
        Self::build(
            None,
            api_base.into(),
            repo.into(),
            current_version,
            staging_dir,
            platform,
            cfg!(test),
        )
    }

    /// Creates a controller with custom `dl.getinkling.dev` manifest base and GitHub API fallback base.
    /// Plaintext loopback HTTP (`127.0.0.1` / `localhost` / `[::1]`) is only permitted under `#[cfg(test)]`.
    #[must_use]
    pub fn with_endpoints(
        dl_base: impl Into<String>,
        api_base: impl Into<String>,
        repo: impl Into<String>,
        current_version: String,
        staging_dir: PathBuf,
        platform: TargetPlatform,
    ) -> Self {
        let base = dl_base.into();
        let dl_base = (!base.trim().is_empty()).then_some(base);
        Self::build(
            dl_base,
            api_base.into(),
            repo.into(),
            current_version,
            staging_dir,
            platform,
            cfg!(test),
        )
    }

    fn build(
        dl_base: Option<String>,
        api_base: String,
        repo: String,
        current_version: String,
        staging_dir: PathBuf,
        platform: TargetPlatform,
        allow_loopback_http: bool,
    ) -> Self {
        let initial = UpdateState {
            current_version,
            channel: UpdateChannel::Stable,
            automatic_updates: false,
            can_install: false,
            missed_install: None,
            phase: UpdatePhase::Idle,
        };
        let (tx, _) = watch::channel(initial.clone());
        let policy = redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("too many update redirects");
            }
            if validate_update_url(attempt.url().as_str(), allow_loopback_http).is_err() {
                return attempt.error("blocked insecure update redirect");
            }
            attempt.follow()
        });
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(FEED_TIMEOUT)
            .redirect(policy)
            .user_agent(format!("Inkling-Updater/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("reqwest client");
        Self {
            dl_base,
            api_base,
            repo,
            staging_dir,
            platform,
            allow_loopback_http,
            client,
            state: Arc::new(RwLock::new(initial)),
            tx,
            cancel_download: Arc::new(Mutex::new(None)),
            manifest_cache: Arc::new(Mutex::new(ManifestCache::default())),
            install_target: None,
            preferences: None,
            installing: std::sync::Mutex::new(None),
            operation: Mutex::new(()),
            quit: watch::channel(false).0,
            after_exit: std::sync::Mutex::new(None),
        }
    }

    /// Keeps the automatic updates choice, and the version last installed, in the JSON
    /// file at `path`.
    #[must_use]
    pub fn with_preferences(mut self, path: PathBuf) -> Self {
        let saved: Preferences = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let version = |raw: &str| parse_release_version(raw).ok();
        let current = version(&self.tx.borrow().current_version);
        let missed = saved
            .installing
            .clone()
            .filter(|wanted| version(wanted) > current);
        let restore = |state: &mut UpdateState| {
            state.automatic_updates = saved.automatic_updates;
            state.missed_install.clone_from(&missed);
        };
        if let Some(state) = Arc::get_mut(&mut self.state) {
            restore(state.get_mut());
        }
        self.tx.send_modify(restore);
        self.installing = std::sync::Mutex::new(saved.installing);
        self.preferences = Some(path);
        self
    }

    /// Names the installed copy to replace. Without one, inkling still reports new
    /// versions but neither downloads nor installs them.
    pub fn set_install_target(&mut self, target: Option<InstallTarget>) {
        if let Some(InstallTarget::Nsis(exe)) = &target {
            crate::nsis::remove_leftovers(exe);
        }
        self.platform.package = target.as_ref().map(InstallTarget::package);
        let can_install = target.is_some();
        if let Some(state) = Arc::get_mut(&mut self.state) {
            state.get_mut().can_install = can_install;
        }
        self.tx.send_modify(|state| state.can_install = can_install);
        self.install_target = target;
    }

    /// Turns `true` when an install needs the host to quit and call [`Self::finish_on_exit`].
    #[must_use]
    pub fn quit_requests(&self) -> watch::Receiver<bool> {
        self.quit.subscribe()
    }

    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<UpdateState> {
        self.tx.subscribe()
    }

    pub async fn state(&self) -> UpdateState {
        self.state.read().await.clone()
    }

    /// Switches channel, dropping anything found or downloaded on the old one.
    pub async fn set_channel(&self, channel: UpdateChannel) -> UpdateState {
        if self.state().await.channel == channel {
            return self.state().await;
        }
        self.cancel_download().await;
        let _running = self.operation.lock().await;
        let next = {
            let mut guard = self.state.write().await;
            guard.channel = channel;
            guard.phase = UpdatePhase::Idle;
            guard.clone()
        };
        let _ = self.tx.send(next.clone());
        next
    }

    pub async fn set_automatic_updates(&self, enabled: bool) -> UpdateState {
        let next = {
            let mut guard = self.state.write().await;
            guard.automatic_updates = enabled;
            guard.clone()
        };
        let _ = self.tx.send(next.clone());
        self.save_preferences(&next).await;
        next
    }

    /// Notes that `version` is about to be installed, so a later launch can tell if
    /// it never arrived.
    pub(super) async fn remember_install(&self, version: &str) {
        if let Ok(mut held) = self.installing.lock() {
            *held = Some(version.to_owned());
        }
        self.save_preferences(&self.state().await).await;
    }

    async fn save_preferences(&self, state: &UpdateState) {
        let Some(path) = &self.preferences else {
            return;
        };
        if let Some(parent) = path.parent()
            && let Err(err) = tokio::fs::create_dir_all(parent).await
        {
            tracing::warn!(error = %err, "update settings directory could not be created");
            return;
        }
        let preferences = Preferences {
            automatic_updates: state.automatic_updates,
            installing: self.installing.lock().map_or(None, |held| held.clone()),
        };
        let temporary = path.with_extension(format!("{}.json.tmp", std::process::id()));
        let written = match serde_json::to_vec(&preferences) {
            Ok(bytes) => match tokio::fs::write(&temporary, bytes).await {
                Ok(()) => tokio::fs::rename(&temporary, path).await,
                Err(err) => Err(err),
            },
            Err(err) => Err(err.into()),
        };
        if let Err(err) = written {
            let _ = tokio::fs::remove_file(&temporary).await;
            tracing::warn!(error = %err, "update settings could not be saved");
        }
    }

    pub(super) async fn set_phase(&self, phase: UpdatePhase) -> UpdateState {
        let next = {
            let mut guard = self.state.write().await;
            guard.phase = phase;
            guard.clone()
        };
        let _ = self.tx.send(next.clone());
        next
    }

    /// Checks `dl.getinkling.dev` `manifest.json` first, falling back to GitHub Releases on failure.
    ///
    /// A verified download of the release still on offer stays ready, also when the
    /// check fails. A check while another update step runs changes nothing.
    pub async fn check_now(&self) -> UpdateState {
        let Ok(_running) = self.operation.try_lock() else {
            return self.state().await;
        };
        let previous = self.state().await.phase;
        if matches!(previous, UpdatePhase::Installing { .. }) {
            return self.state().await;
        }
        self.set_phase(UpdatePhase::Checking).await;
        let snapshot = self.state().await;

        let result = self.fetch_latest_release(&snapshot).await;
        let next = resolve_check_outcome(previous, result);
        self.set_phase(next).await
    }

    async fn fetch_latest_release(
        &self,
        snapshot: &UpdateState,
    ) -> Result<Option<ReleaseInfo>, UpdateError> {
        let Some(dl_base) = &self.dl_base else {
            return self.check_github_releases(snapshot).await;
        };
        match self.check_manifest_feed(dl_base, snapshot).await {
            Ok(found) => Ok(found),
            Err(err) => {
                tracing::warn!(error = %err, "manifest feed check failed; falling back to GitHub Releases");
                self.check_github_releases(snapshot).await
            }
        }
    }

    async fn check_manifest_feed(
        &self,
        dl_base: &str,
        snapshot: &UpdateState,
    ) -> Result<Option<ReleaseInfo>, UpdateError> {
        match snapshot.channel {
            UpdateChannel::Stable => {
                self.fetch_single_manifest_feed(dl_base, "latest", snapshot, true)
                    .await
            }
            UpdateChannel::Nightly => {
                let nightly_res = self
                    .fetch_single_manifest_feed(dl_base, "nightly", snapshot, false)
                    .await;
                let stable_res = self
                    .fetch_single_manifest_feed(dl_base, "latest", snapshot, false)
                    .await;
                let nightly = nightly_res?;
                match stable_res {
                    Ok(stable) => Ok(pick_newer_release(nightly, stable)),
                    Err(_) => Ok(nightly),
                }
            }
        }
    }

    async fn fetch_single_manifest_feed(
        &self,
        dl_base: &str,
        feed: &str,
        snapshot: &UpdateState,
        use_etag_cache: bool,
    ) -> Result<Option<ReleaseInfo>, UpdateError> {
        let url = format!("{}/{feed}/manifest.json", dl_base.trim_end_matches('/'));
        let validated_url = validate_update_url(&url, self.allow_loopback_http)?;
        let cached_etag = if use_etag_cache {
            let cache = self.manifest_cache.lock().await;
            if cache.channel == Some(snapshot.channel) {
                cache.etag.clone()
            } else {
                None
            }
        } else {
            None
        };

        let mut request = self.client.get(validated_url).timeout(FEED_TIMEOUT);
        if let Some(etag) = cached_etag.as_deref() {
            request = request.header(header::IF_NONE_MATCH, etag);
        }
        let resp = request.send().await?;
        if use_etag_cache && resp.status() == StatusCode::NOT_MODIFIED {
            let cache = self.manifest_cache.lock().await;
            if cache.channel == Some(snapshot.channel) {
                return Ok(cache.release.clone());
            }
        }
        if !resp.status().is_success() {
            return Err(UpdateError::ApiStatus(resp.status().as_u16()));
        }

        let response_etag = resp
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let manifest: ReleaseManifest = resp.json().await?;
        let selected = select_from_manifest(
            &snapshot.current_version,
            snapshot.channel,
            self.platform,
            &manifest,
            dl_base,
        )?;
        if use_etag_cache {
            let mut cache = self.manifest_cache.lock().await;
            cache.channel = Some(snapshot.channel);
            cache.etag = response_etag;
            cache.release.clone_from(&selected);
        }
        Ok(selected)
    }

    async fn check_github_releases(
        &self,
        snapshot: &UpdateState,
    ) -> Result<Option<ReleaseInfo>, UpdateError> {
        let url = format!(
            "{}/repos/{}/releases?per_page=20",
            self.api_base.trim_end_matches('/'),
            self.repo
        );
        let validated_url = validate_update_url(&url, self.allow_loopback_http)?;
        let resp = self
            .client
            .get(validated_url)
            .timeout(FEED_TIMEOUT)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(UpdateError::ApiStatus(resp.status().as_u16()));
        }
        let releases: Vec<GithubRelease> = resp.json().await?;
        select_best_update(
            &snapshot.current_version,
            snapshot.channel,
            self.platform,
            &releases,
        )
    }

    /// Spawns a background scheduler checking for updates on `interval`.
    pub fn spawn_scheduler(
        self: &Arc<Self>,
        interval: Duration,
        mut shutdown: watch::Receiver<bool>,
    ) -> tokio::task::JoinHandle<()> {
        let controller = Arc::clone(self);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    _ = ticker.tick() => {
                        let phase = controller.state().await.phase;
                        if !matches!(phase, UpdatePhase::Ready { .. }) {
                            let _ = controller.check_now().await;
                            controller.start_automatic_download().await;
                        }
                    }
                    _ = shutdown.changed() => {
                        if *shutdown.borrow() {
                            break;
                        }
                    }
                }
            }
        })
    }
}

fn resolve_check_outcome(
    previous: UpdatePhase,
    result: Result<Option<ReleaseInfo>, UpdateError>,
) -> UpdatePhase {
    match result {
        Ok(Some(release)) => match previous {
            UpdatePhase::Ready {
                release: ref staged,
                ..
            } if staged.version == release.version
                && staged.expected_sha256 == release.expected_sha256 =>
            {
                previous
            }
            _ => UpdatePhase::Available { release },
        },
        Ok(None) => UpdatePhase::UpToDate,
        Err(err) => {
            tracing::warn!(error = %err, "release check failed");
            match previous {
                UpdatePhase::Ready { .. } => previous,
                _ => UpdatePhase::Error {
                    message: err.to_string(),
                    release: None,
                },
            }
        }
    }
}
