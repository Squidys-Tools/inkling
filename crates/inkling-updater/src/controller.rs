use crate::github::{
    GithubRelease, ReleaseManifest, parse_release_version, select_best_update,
    select_from_manifest, validate_asset_name,
};
use crate::install::{InstallTarget, Installer};
use crate::model::{
    MAX_ASSET_BYTES, ReleaseInfo, UpdateChannel, UpdateError, UpdatePhase, UpdateState,
};
use crate::platform::TargetPlatform;
use reqwest::{Client, StatusCode, Url, header, redirect};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufWriter};
use tokio::sync::{Mutex, RwLock, watch};

/// Primary download CDN base hosting `{latest,nightly}/manifest.json` and release assets.
pub const DEFAULT_DL_BASE: &str = "https://dl.getinkling.dev";
/// Default GitHub repository polled as fallback for releases.
pub const DEFAULT_GITHUB_REPO: &str = "getinkling/inkling";
/// Default periodic check cadence (4 hours).
pub const DEFAULT_CHECK_INTERVAL: Duration = Duration::from_hours(4);
/// A whole feed request. A download has no overall limit, only one on silence.
const FEED_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_WRITE_BUFFER_BYTES: usize = 64 * 1024;
const PROGRESS_REPORT_STEP_BYTES: u64 = 256 * 1024;

/// What a host must do once an install has started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quit {
    /// The new version is in place: start it again.
    Restart,
    /// An installer is waiting for inkling to exit, and reopens it itself.
    Exit,
}

/// The choices in `updates.json` that outlive a launch.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    channel: UpdateChannel,
    automatic_updates: bool,
}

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
    install_target: Option<InstallTarget>,
    preferences: Option<PathBuf>,
    /// Held by whichever of check, download or install is running.
    operation: Mutex<()>,
    quit: watch::Sender<Option<Quit>>,
    installer: std::sync::Mutex<Option<Installer>>,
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
            operation: Mutex::new(()),
            quit: watch::channel(None).0,
            installer: std::sync::Mutex::new(None),
        }
    }

    /// Keeps the channel and the automatic updates choice in the JSON file at `path`.
    #[must_use]
    pub fn with_preferences(mut self, path: PathBuf) -> Self {
        let saved: Preferences = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        if let Some(state) = Arc::get_mut(&mut self.state) {
            let state = state.get_mut();
            state.channel = saved.channel;
            state.automatic_updates = saved.automatic_updates;
        }
        self.tx.send_modify(|state| {
            state.channel = saved.channel;
            state.automatic_updates = saved.automatic_updates;
        });
        self.preferences = Some(path);
        self
    }

    /// Names the installed copy to replace. Without one, inkling still reports new
    /// versions but neither downloads nor installs them.
    pub fn set_install_target(&mut self, target: Option<InstallTarget>) {
        self.platform.package = target.as_ref().map(InstallTarget::package);
        self.install_target = target;
    }

    /// Changes to `Some` when an install needs the host to quit.
    #[must_use]
    pub fn quit_requests(&self) -> watch::Receiver<Option<Quit>> {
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
        self.save_preferences(&next).await;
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

    async fn save_preferences(&self, state: &UpdateState) {
        let Some(path) = &self.preferences else {
            return;
        };
        let preferences = Preferences {
            channel: state.channel,
            automatic_updates: state.automatic_updates,
        };
        let temporary = path.with_extension("json.tmp");
        let written = match serde_json::to_vec(&preferences) {
            Ok(bytes) => match tokio::fs::write(&temporary, bytes).await {
                Ok(()) => tokio::fs::rename(&temporary, path).await,
                Err(err) => Err(err),
            },
            Err(err) => Err(err.into()),
        };
        if let Err(err) = written {
            tracing::warn!(error = %err, "update settings could not be saved");
        }
    }

    async fn set_phase(&self, phase: UpdatePhase) -> UpdateState {
        let mut guard = self.state.write().await;
        guard.phase = phase;
        let next = guard.clone();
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

        let next = match result {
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
        };
        self.set_phase(next).await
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

    /// Downloads the release on offer into `staging_dir` and verifies its SHA-256.
    pub async fn download_available(&self) -> Result<PathBuf, UpdateError> {
        let _running = self.operation.lock().await;
        let current = self.state().await;
        let release = match current.phase {
            UpdatePhase::Available { release }
            | UpdatePhase::Error {
                release: Some(release),
                ..
            } => release,
            UpdatePhase::Ready { staged_path, .. } => return Ok(staged_path),
            _ => return Err(UpdateError::NoMatchingAsset(current.current_version)),
        };

        let (cancel_tx, cancel_rx) = watch::channel(false);
        *self.cancel_download.lock().await = Some(cancel_tx);
        let download_result = self.stage(&release, cancel_rx).await;
        *self.cancel_download.lock().await = None;

        match download_result {
            Ok(dest) => {
                self.set_phase(UpdatePhase::Ready {
                    release,
                    staged_path: dest.clone(),
                    install_error: None,
                })
                .await;
                Ok(dest)
            }
            Err(err) => {
                if matches!(err, UpdateError::Cancelled) {
                    self.set_phase(UpdatePhase::Available { release }).await;
                } else {
                    tracing::warn!(error = %err, "update download failed");
                    self.set_phase(UpdatePhase::Error {
                        message: err.to_string(),
                        release: Some(release),
                    })
                    .await;
                }
                Err(err)
            }
        }
    }

    async fn stage(
        &self,
        release: &ReleaseInfo,
        cancel_rx: watch::Receiver<bool>,
    ) -> Result<PathBuf, UpdateError> {
        if self.install_target.is_none() {
            return Err(UpdateError::CannotSelfUpdate);
        }
        if release.expected_sha256.is_none() {
            return Err(UpdateError::Unverified);
        }
        if release.asset_size > MAX_ASSET_BYTES {
            return Err(UpdateError::AssetTooLarge);
        }
        validate_asset_name(&release.asset_name)?;
        tokio::fs::create_dir_all(&self.staging_dir).await?;
        // Earlier installers are dead weight; one still open on Windows stays put.
        let mut old = tokio::fs::read_dir(&self.staging_dir).await?;
        while let Some(entry) = old.next_entry().await? {
            let _ = tokio::fs::remove_file(entry.path()).await;
        }
        let dest = self.staging_dir.join(safe_filename(&release.asset_name));
        if let Err(err) = self.stream_and_verify(release, &dest, cancel_rx).await {
            let _ = tokio::fs::remove_file(&dest).await;
            return Err(err);
        }
        Ok(dest)
    }

    /// Starts a download in the background when automatic updates ask for one.
    pub async fn start_automatic_download(self: &Arc<Self>) {
        let state = self.state().await;
        if state.automatic_updates
            && self.install_target.is_some()
            && matches!(state.phase, UpdatePhase::Available { .. })
        {
            let controller = Arc::clone(self);
            tokio::spawn(async move {
                let _ = controller.download_available().await;
            });
        }
    }

    /// Installs `version` if it is the verified download, then asks the host to quit.
    /// A failure leaves the download ready and records why.
    pub async fn install(&self, version: &str) -> UpdateState {
        let _running = self.operation.lock().await;
        let UpdatePhase::Ready {
            release,
            staged_path,
            ..
        } = self.state().await.phase
        else {
            return self.state().await;
        };
        if release.version != version {
            return self.state().await;
        }
        self.set_phase(UpdatePhase::Installing {
            release: release.clone(),
        })
        .await;
        match self.apply_staged(&release, &staged_path, true).await {
            Ok(installer) => {
                let quit = if installer.is_some() {
                    Quit::Exit
                } else {
                    Quit::Restart
                };
                self.hold_installer(installer);
                let state = self.state().await;
                self.quit.send_replace(Some(quit));
                state
            }
            Err(err) => {
                tracing::warn!(error = %err, "update install failed");
                self.set_phase(UpdatePhase::Ready {
                    release,
                    staged_path,
                    install_error: Some(err.to_string()),
                })
                .await
            }
        }
    }

    /// The host's last call before its process ends: starts an installer that was
    /// waiting for the exit, or with automatic updates on, installs a ready download.
    pub async fn finish_on_exit(&self) {
        let mut installer = self.installer.lock().map_or(None, |mut held| held.take());
        if installer.is_none()
            && let Ok(_running) = self.operation.try_lock()
        {
            let state = self.state().await;
            if state.automatic_updates
                && let UpdatePhase::Ready {
                    release,
                    staged_path,
                    ..
                } = state.phase
            {
                match self.apply_staged(&release, &staged_path, false).await {
                    Ok(next) => installer = next,
                    Err(err) => tracing::warn!(error = %err, "update install on quit failed"),
                }
            }
        }
        if let Some(installer) = installer
            && let Err(err) = installer.spawn()
        {
            tracing::error!(error = %err, "update installer could not start");
        }
    }

    fn hold_installer(&self, installer: Option<Installer>) {
        if let Ok(mut held) = self.installer.lock() {
            *held = installer;
        }
    }

    /// Checks the download again, since it has sat on disk, then installs it.
    async fn apply_staged(
        &self,
        release: &ReleaseInfo,
        staged: &Path,
        relaunch: bool,
    ) -> Result<Option<Installer>, UpdateError> {
        let target = self
            .install_target
            .clone()
            .ok_or(UpdateError::CannotSelfUpdate)?;
        let expected = release
            .expected_sha256
            .as_deref()
            .ok_or(UpdateError::Unverified)
            .and_then(validate_sha256_hex)?;
        let actual = sha256_of(staged).await?;
        if actual != expected {
            return Err(UpdateError::ChecksumMismatch { expected, actual });
        }
        let staged = staged.to_path_buf();
        tokio::task::spawn_blocking(move || target.apply(&staged, relaunch))
            .await
            .map_err(|err| UpdateError::Install(err.to_string()))?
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

/// Enforces HTTPS-only update manifest and release download URLs, allowing plaintext HTTP
/// strictly for explicit loopback hosts (`127.0.0.1`, `localhost`, `[::1]`) when
/// `allow_loopback_http` is enabled (test environments only).
pub fn validate_update_url(raw: &str, allow_loopback_http: bool) -> Result<Url, UpdateError> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).map_err(|_| UpdateError::InsecureUrl(trimmed.to_owned()))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(UpdateError::InsecureUrl(trimmed.to_owned()));
    }
    let Some(host) = parsed.host_str() else {
        return Err(UpdateError::InsecureUrl(trimmed.to_owned()));
    };
    match parsed.scheme() {
        "https" => Ok(parsed),
        "http" if allow_loopback_http && is_loopback_host(host) => Ok(parsed),
        _ => Err(UpdateError::InsecureUrl(trimmed.to_owned())),
    }
}

async fn sha256_of(path: &Path) -> Result<String, UpdateError> {
    let mut file = File::open(path).await?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; DOWNLOAD_WRITE_BUFFER_BYTES];
    loop {
        let read = file.read(&mut buffer).await?;
        if read == 0 {
            return Ok(hex_lower(&hasher.finalize()));
        }
        hasher.update(&buffer[..read]);
    }
}

#[must_use]
fn is_loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || host == "[::1]"
        || host == "::1"
}

const fn should_emit_download_progress(downloaded: u64, last_reported: u64, total: u64) -> bool {
    last_reported == 0
        || downloaded.saturating_sub(last_reported) >= PROGRESS_REPORT_STEP_BYTES
        || (total > 0 && downloaded >= total)
}

fn safe_filename(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("inkling-update.bin");
    base.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Picks the release with the higher semantic version between two optional candidates.
#[must_use]
pub(crate) fn pick_newer_release(
    first: Option<ReleaseInfo>,
    second: Option<ReleaseInfo>,
) -> Option<ReleaseInfo> {
    match (first, second) {
        (Some(a), Some(b)) => {
            let va = parse_release_version(&a.version).ok();
            let vb = parse_release_version(&b.version).ok();
            match (va, vb) {
                (Some(va), Some(vb)) if vb > va => Some(b),
                _ => Some(a),
            }
        }
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Validates that `raw` is a well-formed 64-character hexadecimal SHA-256 digest
/// (accepting an optional `sha256:` prefix) and returns it lowercased.
pub(crate) fn validate_sha256_hex(raw: &str) -> Result<String, UpdateError> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("sha256:")
        .or_else(|| trimmed.strip_prefix("SHA256:"))
        .unwrap_or(trimmed);
    if stripped.len() != 64 || !stripped.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(UpdateError::ChecksumMismatch {
            expected: raw.to_owned(),
            actual: "invalid-sha256-format".to_owned(),
        });
    }
    Ok(stripped.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_rejects_malformed_sha256_digests() {
        let valid_upper = "ABCDEF0123456789".repeat(4);
        assert_eq!(
            validate_sha256_hex(&valid_upper).expect("valid"),
            valid_upper.to_ascii_lowercase()
        );
        assert_eq!(
            validate_sha256_hex(&format!("sha256:{valid_upper}")).expect("prefixed"),
            valid_upper.to_ascii_lowercase()
        );

        for malformed in [
            "",
            "   ",
            "abcdef",
            &"g".repeat(64),
            &"a".repeat(63),
            &"a".repeat(65),
            "sha256:short",
        ] {
            assert!(
                matches!(
                    validate_sha256_hex(malformed),
                    Err(UpdateError::ChecksumMismatch { .. })
                ),
                "expected rejection for `{malformed}`"
            );
        }
    }

    #[test]
    fn default_github_repo_targets_getinkling_org() {
        assert_eq!(DEFAULT_GITHUB_REPO, "getinkling/inkling");
        let controller = UpdateController::new("0.1.0", PathBuf::from("/tmp/inkling-test"));
        assert_eq!(controller.repo, "getinkling/inkling");
    }

    #[test]
    fn throttles_download_progress_broadcasts_between_chunk_steps() {
        let total = 1024 * 1024;
        assert!(should_emit_download_progress(4096, 0, total));
        assert!(!should_emit_download_progress(8192, 4096, total));
        assert!(should_emit_download_progress(
            4096 + PROGRESS_REPORT_STEP_BYTES,
            4096,
            total
        ));
        assert!(should_emit_download_progress(total, total - 1024, total));
    }

    #[test]
    fn enforces_https_only_update_urls_with_explicit_loopback_exception() {
        assert!(
            validate_update_url("https://dl.getinkling.dev/latest/manifest.json", false).is_ok()
        );
        assert!(
            validate_update_url(
                "https://api.github.com/repos/getinkling/inkling/releases",
                false
            )
            .is_ok()
        );

        for insecure in [
            "http://dl.getinkling.dev/latest/manifest.json",
            "http://example.com/Inkling.dmg",
            "http://127.0.0.1:41930/manifest.json",
            "http://localhost:8080/update.dmg",
            "file:///etc/passwd",
            "ftp://dl.getinkling.dev/update.dmg",
            "https://user:pass@dl.getinkling.dev/latest/manifest.json",
        ] {
            assert!(
                matches!(
                    validate_update_url(insecure, false),
                    Err(UpdateError::InsecureUrl(_))
                ),
                "expected InsecureUrl for {insecure}"
            );
        }

        assert!(validate_update_url("http://127.0.0.1:41930/manifest.json", true).is_ok());
        assert!(validate_update_url("http://localhost:41930/manifest.json", true).is_ok());
        assert!(validate_update_url("http://[::1]:41930/manifest.json", true).is_ok());
        assert!(matches!(
            validate_update_url("http://evil.example.com/update.dmg", true),
            Err(UpdateError::InsecureUrl(_))
        ));
    }

    #[test]
    fn nightly_channel_prefers_newer_stable_release_over_older_nightly() {
        let older_nightly = ReleaseInfo {
            version: "0.1.1-nightly.20261227.1".to_owned(),
            tag_name: "v0.1.1-nightly.20261227.1".to_owned(),
            published_at: None,
            notes: String::new(),
            asset_name: "Inkling-0.1.1-macos-aarch64.dmg".to_owned(),
            asset_url: "https://dl.getinkling.dev/nightly/Inkling-0.1.1-macos-aarch64.dmg"
                .to_owned(),
            asset_size: 1024,
            expected_sha256: Some("a".repeat(64)),
        };
        let newer_stable = ReleaseInfo {
            version: "0.2.0".to_owned(),
            tag_name: "v0.2.0".to_owned(),
            published_at: None,
            notes: String::new(),
            asset_name: "Inkling-0.2.0-macos-aarch64.dmg".to_owned(),
            asset_url: "https://dl.getinkling.dev/v0.2.0/Inkling-0.2.0-macos-aarch64.dmg"
                .to_owned(),
            asset_size: 2048,
            expected_sha256: Some("b".repeat(64)),
        };
        let chosen = pick_newer_release(Some(older_nightly.clone()), Some(newer_stable.clone()))
            .expect("chosen");
        assert_eq!(chosen.version, "0.2.0");

        let newer_nightly = ReleaseInfo {
            version: "0.2.1-nightly.1".to_owned(),
            ..older_nightly
        };
        let chosen_nightly =
            pick_newer_release(Some(newer_nightly), Some(newer_stable)).expect("chosen");
        assert_eq!(chosen_nightly.version, "0.2.1-nightly.1");
    }
}
