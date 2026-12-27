//! Transactional directory swapper and crash-recovery updater for Inkling desktop installs.

use clap::{Parser, Subcommand};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

const STAGING_DIR: &str = ".inkling-staging";
const BACKUP_DIR: &str = ".inkling-backup";

#[derive(Debug, Error)]
pub enum InstallerError {
    #[error("i/o failure during `{step}`: {source}")]
    Io {
        step: &'static str,
        #[source]
        source: std::io::Error,
    },
    #[error("staging directory missing at {0}")]
    MissingStaging(PathBuf),
}

#[derive(Debug, Clone, Parser)]
#[command(
    name = "inkling-installer",
    about = "Atomic installer & updater for Inkling"
)]
pub struct InstallerCli {
    #[command(subcommand)]
    pub command: InstallerCommand,
}

#[derive(Debug, Clone, Subcommand)]
pub enum InstallerCommand {
    /// Atomically swap a staged release into the live install directory.
    Apply { root: PathBuf, staged: PathBuf },
    /// Undo an interrupted swap by restoring the backup directory if present.
    Recover { root: PathBuf },
}

/// Atomically swaps `staged_dir` into `live_dir` with rollback on failure.
///
/// # Errors
/// Returns [`InstallerError`] if renaming or rollback fails.
pub fn atomic_swap(live_dir: &Path, staged_dir: &Path) -> Result<(), InstallerError> {
    if !staged_dir.is_dir() {
        return Err(InstallerError::MissingStaging(staged_dir.to_path_buf()));
    }
    let parent = live_dir.parent().unwrap_or_else(|| Path::new("."));
    let backup = parent.join(BACKUP_DIR);
    let staging_copy = parent.join(STAGING_DIR);

    if backup.exists() {
        fs::remove_dir_all(&backup).map_err(|source| InstallerError::Io {
            step: "clean stale backup",
            source,
        })?;
    }
    if staging_copy.exists() {
        fs::remove_dir_all(&staging_copy).map_err(|source| InstallerError::Io {
            step: "clean stale staging",
            source,
        })?;
    }

    fs::rename(staged_dir, &staging_copy).map_err(|source| InstallerError::Io {
        step: "stage release",
        source,
    })?;

    let had_live = live_dir.exists();
    if had_live && let Err(source) = fs::rename(live_dir, &backup) {
        let _ = fs::rename(&staging_copy, staged_dir);
        return Err(InstallerError::Io {
            step: "backup live install",
            source,
        });
    }

    if let Err(source) = fs::rename(&staging_copy, live_dir) {
        if had_live {
            let _ = fs::rename(&backup, live_dir);
        }
        return Err(InstallerError::Io {
            step: "activate staged install",
            source,
        });
    }

    if backup.exists() {
        let _ = fs::remove_dir_all(&backup);
    }
    Ok(())
}

/// Restores an interrupted update if `.inkling-backup` exists and `live_dir` is absent.
/// Returns `Ok(true)` when a recovery was performed.
///
/// # Errors
/// Returns [`InstallerError`] if recovery fails.
pub fn recover_swap(live_dir: &Path) -> Result<bool, InstallerError> {
    let parent = live_dir.parent().unwrap_or_else(|| Path::new("."));
    let backup = parent.join(BACKUP_DIR);
    if backup.exists() && !live_dir.exists() {
        fs::rename(&backup, live_dir).map_err(|source| InstallerError::Io {
            step: "restore backup",
            source,
        })?;
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn atomic_swap_replaces_live_directory_cleanly() {
        let dir = tempdir().expect("tempdir");
        let live = dir.path().join("app");
        let staged = dir.path().join("next");
        fs::create_dir_all(&live).expect("live");
        fs::create_dir_all(&staged).expect("staged");
        fs::write(live.join("version.txt"), "1.0.0").expect("v1");
        fs::write(staged.join("version.txt"), "2.0.0").expect("v2");

        atomic_swap(&live, &staged).expect("swap");
        assert_eq!(
            fs::read_to_string(live.join("version.txt")).expect("read"),
            "2.0.0"
        );
        assert!(!dir.path().join(BACKUP_DIR).exists());
    }

    #[test]
    fn recover_swap_restores_backup_after_interrupted_update() {
        let dir = tempdir().expect("tempdir");
        let live = dir.path().join("app");
        let backup = dir.path().join(BACKUP_DIR);
        fs::create_dir_all(&backup).expect("backup");
        fs::write(backup.join("version.txt"), "1.0.0").expect("v1");

        let restored = recover_swap(&live).expect("recover");
        assert!(restored);
        assert_eq!(
            fs::read_to_string(live.join("version.txt")).expect("read"),
            "1.0.0"
        );
        assert!(!recover_swap(&live).expect("second recover"));
    }
}
