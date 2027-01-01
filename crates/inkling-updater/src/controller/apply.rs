//! Installing a verified download, and what the host does around it.

use super::UpdateController;
use super::download::DOWNLOAD_WRITE_BUFFER_BYTES;
use super::url_guard::{hex_lower, validate_sha256_hex};
use crate::install::AfterExit;
use crate::model::{ReleaseInfo, UpdateError, UpdatePhase, UpdateState};
use sha2::{Digest, Sha256};
use std::path::Path;
use tokio::fs::File;
use tokio::io::AsyncReadExt;

impl UpdateController {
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
            Ok(after_exit) => {
                if let Ok(mut held) = self.after_exit.lock() {
                    *held = after_exit;
                }
                let state = self.state().await;
                self.quit.send_replace(true);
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

    /// The host's last call before its process ends: starts what was waiting for the
    /// exit, or with automatic updates on, installs a ready download.
    pub async fn finish_on_exit(&self) {
        let mut after_exit = self.after_exit.lock().map_or(None, |mut held| held.take());
        if after_exit.is_none()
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
                    Ok(next) => after_exit = next,
                    Err(err) => tracing::warn!(error = %err, "update install on quit failed"),
                }
            }
        }
        if let Some(after_exit) = after_exit
            && let Err(err) = after_exit.spawn()
        {
            tracing::error!(error = %err, program = %after_exit.program.display(), "could not start after the update");
        }
    }

    /// Checks the download again, since it has sat on disk, then installs it.
    async fn apply_staged(
        &self,
        release: &ReleaseInfo,
        staged: &Path,
        relaunch: bool,
    ) -> Result<Option<AfterExit>, UpdateError> {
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
        self.remember_install(&release.version).await;
        let staged = staged.to_path_buf();
        tokio::task::spawn_blocking(move || target.apply(&staged, relaunch))
            .await
            .map_err(|err| UpdateError::Install(err.to_string()))?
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
