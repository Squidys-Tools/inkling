//! Transactional directory swapper and crash-recovery updater for Inkling desktop installs.

use clap::{Parser, Subcommand};
use std::fs;
use std::io;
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

fn remove_path_with_meta(
    path: &Path,
    meta: &fs::Metadata,
    step: &'static str,
) -> Result<(), InstallerError> {
    let result = if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    result.map_err(|source| InstallerError::Io { step, source })
}

fn remove_path_if_exists(path: &Path, step: &'static str) -> Result<bool, InstallerError> {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Ok(false);
    };
    remove_path_with_meta(path, &meta, step)?;
    Ok(true)
}

fn recover_swap_with_paths(
    live_dir: &Path,
    backup: &Path,
    staging_copy: &Path,
) -> Result<bool, InstallerError> {
    let mut recovered = if let Ok(backup_meta) = fs::symlink_metadata(backup) {
        if live_dir.exists() {
            remove_path_with_meta(backup, &backup_meta, "clean stale backup")?;
        } else {
            fs::rename(backup, live_dir).map_err(|source| InstallerError::Io {
                step: "restore backup",
                source,
            })?;
        }
        true
    } else {
        false
    };

    recovered |= remove_path_if_exists(staging_copy, "clean stale staging")?;
    Ok(recovered)
}

/// Atomically swaps `staged_dir` into `live_dir` with rollback on failure.
///
/// If a prior swap was interrupted leaving a `.inkling-backup` directory behind,
/// it is recovered cleanly before staging the new release so rollback remains intact.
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

    // Recover any interrupted prior swap first: restore missing live_dir from backup
    // instead of deleting the only copy, or remove stale backup/staging leftovers.
    let _ = recover_swap_with_paths(live_dir, &backup, &staging_copy)?;

    fs::rename(staged_dir, &staging_copy).map_err(|source| InstallerError::Io {
        step: "stage release",
        source,
    })?;

    let had_live = match fs::rename(live_dir, &backup) {
        Ok(()) => true,
        Err(err) if err.kind() == io::ErrorKind::NotFound => false,
        Err(source) => {
            let _ = fs::rename(&staging_copy, staged_dir);
            return Err(InstallerError::Io {
                step: "backup live install",
                source,
            });
        }
    };

    if let Err(source) = fs::rename(&staging_copy, live_dir) {
        if had_live {
            let _ = fs::rename(&backup, live_dir);
        }
        return Err(InstallerError::Io {
            step: "activate staged install",
            source,
        });
    }

    if had_live {
        let _ = remove_path_if_exists(&backup, "clean backup");
    }
    Ok(())
}

/// Recovers from an interrupted swap when `.inkling-backup` or `.inkling-staging`
/// remains on disk:
/// - If `live_dir` is absent and `.inkling-backup` exists, restores `.inkling-backup` to `live_dir`.
/// - If `live_dir` already exists and `.inkling-backup` remains from a post-swap crash, removes the stale backup.
/// - Always cleans up any leftover `.inkling-staging` directory.
///
/// Returns `Ok(true)` when recovery or stale-artifact cleanup was performed.
///
/// # Errors
/// Returns [`InstallerError`] if recovery or cleanup fails.
pub fn recover_swap(live_dir: &Path) -> Result<bool, InstallerError> {
    let parent = live_dir.parent().unwrap_or_else(|| Path::new("."));
    let backup = parent.join(BACKUP_DIR);
    let staging_copy = parent.join(STAGING_DIR);
    recover_swap_with_paths(live_dir, &backup, &staging_copy)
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
    fn atomic_swap_installs_cleanly_when_live_dir_is_absent() {
        let dir = tempdir().expect("tempdir");
        let live = dir.path().join("app");
        let staged = dir.path().join("initial");
        fs::create_dir_all(&staged).expect("staged");
        fs::write(staged.join("version.txt"), "1.0.0").expect("v1");

        atomic_swap(&live, &staged).expect("fresh install");
        assert_eq!(
            fs::read_to_string(live.join("version.txt")).expect("read"),
            "1.0.0"
        );
        assert!(!dir.path().join(BACKUP_DIR).exists());
        assert!(!dir.path().join(STAGING_DIR).exists());
    }

    #[test]
    fn recover_swap_restores_backup_after_interrupted_update() {
        let dir = tempdir().expect("tempdir");
        let live = dir.path().join("app");
        let backup = dir.path().join(BACKUP_DIR);
        let stale_staging = dir.path().join(STAGING_DIR);
        fs::create_dir_all(&backup).expect("backup");
        fs::create_dir_all(&stale_staging).expect("stale staging");
        fs::write(backup.join("version.txt"), "1.0.0").expect("v1");
        fs::write(stale_staging.join("version.txt"), "2.0.0-partial").expect("partial");

        let restored = recover_swap(&live).expect("recover");
        assert!(restored);
        assert_eq!(
            fs::read_to_string(live.join("version.txt")).expect("read"),
            "1.0.0"
        );
        assert!(!stale_staging.exists());
        assert!(!recover_swap(&live).expect("second recover"));
    }

    #[test]
    fn cleans_up_leftover_backup_when_live_exists_and_recovers_before_reswap() {
        let dir = tempdir().expect("tempdir");
        let live = dir.path().join("app");
        let backup = dir.path().join(BACKUP_DIR);
        fs::create_dir_all(&live).expect("live");
        fs::create_dir_all(&backup).expect("backup");
        fs::write(live.join("version.txt"), "2.0.0").expect("v2");
        fs::write(backup.join("version.txt"), "1.0.0").expect("v1");

        // Post-activation crash left .inkling-backup alongside live_dir: recover cleans it up.
        assert!(recover_swap(&live).expect("cleanup leftover backup"));
        assert!(!backup.exists());
        assert_eq!(
            fs::read_to_string(live.join("version.txt")).expect("live intact"),
            "2.0.0"
        );
        assert!(!recover_swap(&live).expect("idempotent second recover"));

        // Interrupted swap left only .inkling-backup (live_dir missing): atomic_swap recovers first.
        fs::rename(&live, &backup).expect("simulate interrupted swap");
        assert!(!live.exists());
        let next = dir.path().join("release-3");
        fs::create_dir_all(&next).expect("next");
        fs::write(next.join("version.txt"), "3.0.0").expect("v3");

        atomic_swap(&live, &next).expect("swap after interrupted swap");
        assert_eq!(
            fs::read_to_string(live.join("version.txt")).expect("v3 live"),
            "3.0.0"
        );
        assert!(!backup.exists());
        assert!(!dir.path().join(STAGING_DIR).exists());
    }
}
