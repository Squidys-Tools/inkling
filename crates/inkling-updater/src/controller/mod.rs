use crate::github::{
    GithubRelease, ReleaseManifest, select_best_update, select_from_manifest, validate_asset_name,
};
use crate::model::{
    MAX_ASSET_BYTES, ReleaseInfo, UpdateChannel, UpdateError, UpdatePhase, UpdateState,
};
use crate::platform::TargetPlatform;
use reqwest::{Client, StatusCode, header, redirect};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::fs::File;
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::sync::{Mutex, RwLock, watch};

/// Primary download CDN base hosting `{latest,nightly}/manifest.json` and release assets.
pub const DEFAULT_DL_BASE: &str = "https://dl.getinkling.dev";
/// Default GitHub repository polled as fallback for releases.
pub const DEFAULT_GITHUB_REPO: &str = "getinkling/inkling";
/// Default periodic check cadence (4 hours).
pub const DEFAULT_CHECK_INTERVAL: Duration = Duration::from_hours(4);
const DOWNLOAD_WRITE_BUFFER_BYTES: usize = 64 * 1024;
const PROGRESS_REPORT_STEP_BYTES: u64 = 256 * 1024;

#[derive(Debug, Default)]
struct ManifestCache {
    channel: Option<UpdateChannel>,
    etag: Option<String>,
    release: Option<ReleaseInfo>,
}

/// Stateful, scheduled updater controller backed by `dl.getinkling.dev` with GitHub Releases fallback.
#[derive(Debug)]
pub struct UpdateController {
    dl_base: Option<String>,
    api_base: String,
    repo: String,
    staging_dir: PathBuf,
    platform: TargetPlatform,
    allow_loopback_http: bool,
    client: Client,
    state: Arc<RwLock<UpdateState>>,
    tx: watch::Sender<UpdateState>,
    cancel_download: Arc<Mutex<Option<watch::Sender<bool>>>>,
    manifest_cache: Arc<Mutex<ManifestCache>>,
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
        let mut guard = self.state.write().await;
        guard.channel = channel;
        let next = guard.clone();
        let _ = self.tx.send(next.clone());
        next
    }

    pub async fn set_automatic_checks(&self, enabled: bool) -> UpdateState {
        let mut guard = self.state.write().await;
        guard.automatic_checks = enabled;
        let next = guard.clone();
        let _ = self.tx.send(next.clone());
        next
    }

    async fn set_phase(&self, phase: UpdatePhase) -> UpdateState {
        let mut guard = self.state.write().await;
        guard.phase = phase;
        let next = guard.clone();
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

    /// Downloads the currently `Available` release into `staging_dir` and verifies SHA-256.
    pub async fn download_available(&self) -> Result<PathBuf, UpdateError> {
        let current = self.state().await;
        let release = match current.phase {
            UpdatePhase::Available { release } => release,
            UpdatePhase::Ready { staged_path, .. } => return Ok(staged_path),
            _ => return Err(UpdateError::NoMatchingAsset(current.current_version)),
        };

        if release.asset_size > MAX_ASSET_BYTES {
            return Err(UpdateError::AssetTooLarge);
        }

        let (cancel_tx, cancel_rx) = watch::channel(false);
        *self.cancel_download.lock().await = Some(cancel_tx);

        tokio::fs::create_dir_all(&self.staging_dir).await?;
        validate_asset_name(&release.asset_name)?;
        let dest = self.staging_dir.join(safe_filename(&release.asset_name));
        let download_result = self.stream_and_verify(&release, &dest, cancel_rx).await;
        *self.cancel_download.lock().await = None;

        match download_result {
            Ok(()) => {
                self.set_phase(UpdatePhase::Ready {
                    release,
                    staged_path: dest.clone(),
                })
                .await;
                Ok(dest)
            }
            Err(err) => {
                let _ = tokio::fs::remove_file(&dest).await;
                if matches!(err, UpdateError::Cancelled) {
                    self.set_phase(UpdatePhase::Available { release }).await;
                } else {
                    self.set_phase(UpdatePhase::Error {
                        message: err.to_string(),
                    })
                    .await;
                }
                Err(err)
            }
        }
    }

    pub async fn cancel_download(&self) {
        if let Some(tx) = self.cancel_download.lock().await.as_ref() {
            let _ = tx.send(true);
        }
    }

    async fn stream_and_verify(
        &self,
        release: &ReleaseInfo,
        dest: &Path,
        cancel_rx: watch::Receiver<bool>,
    ) -> Result<(), UpdateError> {
        let validated_expected = release
            .expected_sha256
            .as_deref()
            .map(validate_sha256_hex)
            .transpose()?;

        let validated_asset_url =
            validate_update_url(&release.asset_url, self.allow_loopback_http)?;
        let mut resp = self.client.get(validated_asset_url).send().await?;
        if !resp.status().is_success() {
            return Err(UpdateError::ApiStatus(resp.status().as_u16()));
        }
        let total = resp.content_length().unwrap_or(release.asset_size);
        if total > MAX_ASSET_BYTES {
            return Err(UpdateError::AssetTooLarge);
        }

        let file = File::create(dest).await?;
        let mut writer = BufWriter::with_capacity(DOWNLOAD_WRITE_BUFFER_BYTES, file);
        let mut hasher = Sha256::new();
        let mut downloaded = 0_u64;
        let mut last_reported = 0_u64;

        while let Some(chunk) = resp.chunk().await? {
            if *cancel_rx.borrow() {
                return Err(UpdateError::Cancelled);
            }
            downloaded = downloaded.saturating_add(u64::try_from(chunk.len()).unwrap_or(0));
            if downloaded > MAX_ASSET_BYTES {
                return Err(UpdateError::AssetTooLarge);
            }
            hasher.update(&chunk);
            writer.write_all(&chunk).await?;
            if should_emit_download_progress(downloaded, last_reported, total) {
                last_reported = downloaded;
                self.set_phase(UpdatePhase::Downloading {
                    release: release.clone(),
                    downloaded_bytes: downloaded,
                    total_bytes: total.max(downloaded),
                })
                .await;
            }
        }
        writer.flush().await?;

        if let Some(expected) = validated_expected {
            let actual = hex_lower(&hasher.finalize());
            if actual != expected {
                return Err(UpdateError::ChecksumMismatch { expected, actual });
            }
        }
        Ok(())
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

mod url_guard;
pub use url_guard::validate_update_url;
pub(crate) use url_guard::{hex_lower, pick_newer_release, validate_sha256_hex};
use url_guard::{safe_filename, should_emit_download_progress};

#[cfg(test)]
mod tests;
