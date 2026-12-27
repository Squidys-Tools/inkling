//! Background companion launcher & tray controller for Inkling desktop installs.

use clap::Parser;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CompanionError {
    #[error("library directory does not exist: {0}")]
    MissingLibrary(PathBuf),
    #[error("failed to spawn inkling executable `{program}`: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
}

/// CLI options for `inkling-companion`, preserving sign-in entry compatibility.
#[derive(Debug, Clone, Parser, PartialEq, Eq)]
#[command(
    name = "inkling-companion",
    about = "Background launcher and tray helper for Inkling"
)]
pub struct CompanionCli {
    /// Library directory path (required; never guessed).
    #[arg(long = "library-directory")]
    pub library_directory: PathBuf,

    /// Path to the `inkling` desktop executable.
    #[arg(long = "inkling-executable", default_value = "inkling")]
    pub inkling_executable: OsString,

    /// Show the tray icon for an already-running library service instead of launching the app.
    #[arg(long)]
    pub tray: bool,

    /// Accepted for backwards compatibility with earlier sign-in entries.
    #[arg(long = "no-wake", hide = true)]
    pub no_wake: bool,
}

/// Launches the Inkling desktop executable pointing at the configured library directory.
///
/// # Errors
/// Returns [`CompanionError`] if the library directory does not exist or spawning fails.
pub fn launch_inkling(opts: &CompanionCli) -> Result<u32, CompanionError> {
    if !opts.library_directory.exists() {
        return Err(CompanionError::MissingLibrary(
            opts.library_directory.clone(),
        ));
    }
    let child = Command::new(&opts.inkling_executable)
        .arg("--library-directory")
        .arg(&opts.library_directory)
        .spawn()
        .map_err(|source| CompanionError::Spawn {
            program: opts.inkling_executable.to_string_lossy().into_owned(),
            source,
        })?;
    Ok(child.id())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_explicit_library_directory() {
        assert!(CompanionCli::try_parse_from(["inkling-companion"]).is_err());
        assert!(CompanionCli::try_parse_from(["inkling-companion", "--tray"]).is_err());
    }

    #[test]
    fn parses_tray_and_legacy_no_wake_flags() {
        let parsed = CompanionCli::try_parse_from([
            "inkling-companion",
            "--tray",
            "--library-directory",
            "/tmp/lib",
            "--inkling-executable",
            "/usr/bin/inkling",
        ])
        .expect("parse tray");
        assert!(parsed.tray);
        assert_eq!(parsed.library_directory, PathBuf::from("/tmp/lib"));
        assert_eq!(
            parsed.inkling_executable,
            OsString::from("/usr/bin/inkling")
        );

        let legacy = CompanionCli::try_parse_from([
            "inkling-companion",
            "--library-directory=/tmp/lib",
            "--no-wake",
        ])
        .expect("parse legacy");
        assert!(!legacy.tray);
        assert!(legacy.no_wake);
    }
}
