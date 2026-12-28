//! Background companion launcher & tray controller for Inkling desktop installs.

use clap::Parser;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use thiserror::Error;

/// Maximum payload size permitted in a browser native messaging frame (1 MiB).
pub const MAX_NATIVE_MESSAGE_BYTES: usize = 1024 * 1024;

/// Errors returned when encoding or decoding length-prefixed native messaging frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FramingError {
    #[error("native message payload exceeds {MAX_NATIVE_MESSAGE_BYTES} byte limit")]
    MessageTooLarge,
    #[error("native message frame is truncated")]
    TruncatedFrame,
}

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

/// Encodes a native messaging JSON payload into a caller-supplied reusable buffer
/// with a 4-byte native-endian length prefix and single upfront reservation.
pub fn encode_native_message_into(payload: &[u8], out: &mut Vec<u8>) -> Result<(), FramingError> {
    if payload.len() > MAX_NATIVE_MESSAGE_BYTES {
        return Err(FramingError::MessageTooLarge);
    }
    let Ok(len_u32) = u32::try_from(payload.len()) else {
        return Err(FramingError::MessageTooLarge);
    };
    out.clear();
    out.reserve(4 + payload.len());
    out.extend_from_slice(&len_u32.to_ne_bytes());
    out.extend_from_slice(payload);
    Ok(())
}

/// Encodes a native messaging JSON payload into a single preallocated frame buffer.
pub fn encode_native_message(payload: &[u8]) -> Result<Vec<u8>, FramingError> {
    if payload.len() > MAX_NATIVE_MESSAGE_BYTES {
        return Err(FramingError::MessageTooLarge);
    }
    let mut buf = Vec::with_capacity(4 + payload.len());
    encode_native_message_into(payload, &mut buf)?;
    Ok(buf)
}

/// Decodes a length-prefixed native messaging frame as a zero-copy payload slice.
pub fn decode_native_message(frame: &[u8]) -> Result<&[u8], FramingError> {
    let Some(header) = frame.get(..4) else {
        return Err(FramingError::TruncatedFrame);
    };
    let len_bytes: [u8; 4] = header
        .try_into()
        .map_err(|_| FramingError::TruncatedFrame)?;
    let payload_len = usize::try_from(u32::from_ne_bytes(len_bytes))
        .map_err(|_| FramingError::MessageTooLarge)?;
    if payload_len > MAX_NATIVE_MESSAGE_BYTES {
        return Err(FramingError::MessageTooLarge);
    }
    let end = 4_usize
        .checked_add(payload_len)
        .ok_or(FramingError::MessageTooLarge)?;
    frame.get(4..end).ok_or(FramingError::TruncatedFrame)
}

/// Builds the [`Command`] to launch the Inkling desktop executable without cloning CLI paths.
#[must_use]
pub fn build_launch_command(opts: &CompanionCli) -> Command {
    let mut cmd = Command::new(&opts.inkling_executable);
    cmd.arg("--library-directory").arg(&opts.library_directory);
    cmd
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
    let child = build_launch_command(opts)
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

    #[test]
    fn encodes_and_decodes_native_messaging_frames_with_buffer_reuse() {
        let payload = br#"{"action":"capture","url":"https://example.com"}"#;
        let frame = encode_native_message(payload).expect("encode");
        assert_eq!(frame.len(), 4 + payload.len());
        assert_eq!(decode_native_message(&frame).expect("decode"), payload);

        let mut reusable = Vec::with_capacity(256);
        let initial_cap = reusable.capacity();
        encode_native_message_into(br#"{"ok":true}"#, &mut reusable).expect("reuse 1");
        assert_eq!(
            decode_native_message(&reusable).expect("decode 1"),
            br#"{"ok":true}"#
        );
        encode_native_message_into(payload, &mut reusable).expect("reuse 2");
        assert_eq!(reusable.capacity(), initial_cap);
        assert_eq!(decode_native_message(&reusable).expect("decode 2"), payload);

        assert_eq!(
            decode_native_message(&frame[..3]),
            Err(FramingError::TruncatedFrame)
        );
        assert_eq!(
            decode_native_message(&frame[..frame.len() - 1]),
            Err(FramingError::TruncatedFrame)
        );
        let oversized = vec![b'x'; MAX_NATIVE_MESSAGE_BYTES + 1];
        assert_eq!(
            encode_native_message(&oversized),
            Err(FramingError::MessageTooLarge)
        );
    }
}
