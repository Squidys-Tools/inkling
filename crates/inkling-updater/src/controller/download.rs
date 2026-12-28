use crate::controller::UpdateController;
use crate::controller::url_guard::{
    hex_lower, safe_filename, should_emit_download_progress, validate_sha256_hex,
    validate_update_url,
};
use crate::github::validate_asset_name;
use crate::model::{MAX_ASSET_BYTES, ReleaseInfo, UpdateError, UpdatePhase};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio::fs::File;
use tokio::io::{AsyncWriteExt, BufWriter};
use tokio::sync::watch;

const DOWNLOAD_WRITE_BUFFER_BYTES: usize = 64 * 1024;
pub(super) const PROGRESS_REPORT_STEP_BYTES: u64 = 256 * 1024;

impl UpdateController {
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
}
