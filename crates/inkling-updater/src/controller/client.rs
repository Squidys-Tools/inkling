use crate::controller::url_guard::{pick_newer_release, validate_update_url};
use crate::github::{GithubRelease, ReleaseManifest, select_best_update, select_from_manifest};
use crate::model::{ReleaseInfo, UpdateChannel, UpdateError, UpdatePhase, UpdateState};
use crate::platform::TargetPlatform;
use reqwest::{Client, StatusCode, header, redirect};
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
            automatic_checks: true,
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
            .timeout(Duration::from_secs(30))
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
        }
    }

    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<UpdateState> {
        self.tx.subscribe()
    }

    pub async fn state(&self) -> UpdateState {
        self.state.read().await.clone()
    }

    pub async fn set_channel(&self, channel: UpdateChannel) -> UpdateState {
        let next = {
            let mut guard = self.state.write().await;
            guard.channel = channel;
            guard.clone()
        };
        let _ = self.tx.send(next.clone());
        next
    }

    pub async fn set_automatic_checks(&self, enabled: bool) -> UpdateState {
        let next = {
            let mut guard = self.state.write().await;
            guard.automatic_checks = enabled;
            guard.clone()
        };
        let _ = self.tx.send(next.clone());
        next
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
    pub async fn check_now(&self) -> UpdateState {
        self.set_phase(UpdatePhase::Checking).await;
        let snapshot = self.state().await;

        let result = if let Some(dl_base) = &self.dl_base {
            match self.check_manifest_feed(dl_base, &snapshot).await {
                Ok(found) => Ok(found),
                Err(err) => {
                    tracing::warn!(error = %err, "manifest feed check failed; falling back to GitHub Releases");
                    self.check_github_releases(&snapshot).await
                }
            }
        } else {
            self.check_github_releases(&snapshot).await
        };

        match result {
            Ok(Some(release)) => self.set_phase(UpdatePhase::Available { release }).await,
            Ok(None) => self.set_phase(UpdatePhase::UpToDate).await,
            Err(err) => {
                tracing::warn!(error = %err, "release check failed");
                self.set_phase(UpdatePhase::Error {
                    message: err.to_string(),
                })
                .await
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

        let mut request = self.client.get(validated_url);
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
                        let st = controller.state().await;
                        if st.automatic_checks
                            && !matches!(
                                st.phase,
                                UpdatePhase::Downloading { .. } | UpdatePhase::Ready { .. }
                            )
                        {
                            let _ = controller.check_now().await;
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
