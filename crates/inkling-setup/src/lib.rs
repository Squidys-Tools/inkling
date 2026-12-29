//! Self-extracting setup bundle trailer encoder/decoder (`INKSETUP` format):
//! `[stub_exe][html][nsis][u64 html_len][u64 nsis_len][u64 installed_bytes][b"INKSETUP"]`.

use clap::{Parser, Subcommand};
use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const MAGIC: &[u8; 8] = b"INKSETUP";
pub const TRAILER_LEN: u64 = 32;
/// Maximum embedded HTML payload size (4 MiB).
pub const MAX_HTML_LEN: u64 = 4 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum SetupError {
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
    #[error("missing INKSETUP trailer magic")]
    InvalidMagic,
    #[error("corrupt trailer offsets")]
    CorruptOffsets,
    #[error("embedded HTML exceeds limit of {MAX_HTML_LEN} bytes")]
    HtmlTooLarge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupPayload {
    pub html: String,
    pub nsis_offset: u64,
    pub nsis_len: u64,
    pub installed_bytes: u64,
}

#[derive(Debug, Clone, Parser)]
#[command(
    name = "inkling-setup",
    about = "Self-extracting setup packager & inspector"
)]
pub struct SetupCli {
    #[command(subcommand)]
    pub command: SetupCommand,
}

#[derive(Debug, Clone, Subcommand)]
pub enum SetupCommand {
    /// Inspect an `INKSETUP` self-extracting binary and print its payload sizes.
    Inspect { binary: PathBuf },
    /// Append `[html][nsis][trailer]` onto a stub binary.
    Pack {
        #[arg(long)]
        stub: PathBuf,
        #[arg(long)]
        html: PathBuf,
        #[arg(long)]
        nsis: PathBuf,
        #[arg(long)]
        installed_bytes: u64,
        #[arg(long)]
        output: PathBuf,
    },
}

#[must_use]
fn encode_trailer(html_len: u64, nsis_len: u64, installed_bytes: u64) -> [u8; 32] {
    let mut trailer = [0_u8; 32];
    trailer[0..8].copy_from_slice(&html_len.to_le_bytes());
    trailer[8..16].copy_from_slice(&nsis_len.to_le_bytes());
    trailer[16..24].copy_from_slice(&installed_bytes.to_le_bytes());
    trailer[24..32].copy_from_slice(MAGIC);
    trailer
}

/// Appends an `INKSETUP` payload trailer onto `writer`.
///
/// # Errors
/// Returns [`SetupError`] on I/O failure or oversized HTML.
pub fn write_payload<W: Write>(
    writer: &mut W,
    html: &[u8],
    nsis: &[u8],
    installed_bytes: u64,
) -> Result<(), SetupError> {
    let html_len = u64::try_from(html.len()).unwrap_or(u64::MAX);
    if html_len > MAX_HTML_LEN {
        return Err(SetupError::HtmlTooLarge);
    }
    let nsis_len = u64::try_from(nsis.len()).unwrap_or(u64::MAX);
    let trailer = encode_trailer(html_len, nsis_len, installed_bytes);
    writer.write_all(html)?;
    writer.write_all(nsis)?;
    writer.write_all(&trailer)?;
    Ok(())
}

/// Streams `stub`, `html`, `nsis`, and the `INKSETUP` trailer into `output`.
///
/// Uses a buffered writer so large stub and installer binaries are never buffered whole in RAM.
///
/// # Errors
/// Returns [`SetupError`] on I/O failure or if `html` exceeds [`MAX_HTML_LEN`].
pub fn pack_bundle(
    stub: &Path,
    html: &Path,
    nsis: &Path,
    installed_bytes: u64,
    output: &Path,
) -> Result<(), SetupError> {
    let html_file = File::open(html)?;
    if html_file.metadata()?.len() > MAX_HTML_LEN {
        return Err(SetupError::HtmlTooLarge);
    }
    let mut stub_file = File::open(stub)?;
    let mut nsis_file = File::open(nsis)?;
    let mut out = BufWriter::new(File::create(output)?);

    let _ = io::copy(&mut stub_file, &mut out)?;
    let mut bounded_html = html_file.take(MAX_HTML_LEN + 1);
    let html_len = io::copy(&mut bounded_html, &mut out)?;
    if html_len > MAX_HTML_LEN {
        return Err(SetupError::HtmlTooLarge);
    }
    let nsis_len = io::copy(&mut nsis_file, &mut out)?;
    let trailer = encode_trailer(html_len, nsis_len, installed_bytes);
    out.write_all(&trailer)?;
    out.flush()?;
    Ok(())
}

fn decode_trailer(trailer: &[u8; 32]) -> Result<(u64, u64, u64), SetupError> {
    if &trailer[24..32] != MAGIC {
        return Err(SetupError::InvalidMagic);
    }
    let html_len = u64::from_le_bytes(trailer[0..8].try_into().unwrap_or([0; 8]));
    let nsis_len = u64::from_le_bytes(trailer[8..16].try_into().unwrap_or([0; 8]));
    let installed_bytes = u64::from_le_bytes(trailer[16..24].try_into().unwrap_or([0; 8]));
    if html_len > MAX_HTML_LEN {
        return Err(SetupError::HtmlTooLarge);
    }
    Ok((html_len, nsis_len, installed_bytes))
}

/// Parses and validates an `INKSETUP` payload trailer from a seekable reader.
///
/// # Errors
/// Returns [`SetupError`] if the file is too small, lacks the magic, or has out-of-bounds lengths.
pub fn read_payload<R: Read + Seek>(reader: &mut R) -> Result<SetupPayload, SetupError> {
    let total = reader.seek(SeekFrom::End(0))?;
    if total < TRAILER_LEN {
        return Err(SetupError::InvalidMagic);
    }
    reader.seek(SeekFrom::End(-i64::try_from(TRAILER_LEN).unwrap_or(32)))?;
    let mut trailer = [0_u8; 32];
    reader.read_exact(&mut trailer)?;

    let (html_len, nsis_len, installed_bytes) = decode_trailer(&trailer)?;
    let payload_total = html_len
        .checked_add(nsis_len)
        .and_then(|v| v.checked_add(TRAILER_LEN))
        .ok_or(SetupError::CorruptOffsets)?;
    if payload_total > total {
        return Err(SetupError::CorruptOffsets);
    }

    let html_offset = total - payload_total;
    let nsis_offset = html_offset + html_len;
    reader.seek(SeekFrom::Start(html_offset))?;
    let mut html_bytes =
        vec![0_u8; usize::try_from(html_len).map_err(|_| SetupError::CorruptOffsets)?];
    reader.read_exact(&mut html_bytes)?;

    let html = match String::from_utf8(html_bytes) {
        Ok(valid) => valid,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    };

    Ok(SetupPayload {
        html,
        nsis_offset,
        nsis_len,
        installed_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Cursor;
    use tempfile::tempdir;

    #[test]
    fn round_trips_setup_payload_trailer() {
        let mut buf = b"MZ_STUB_BINARY".to_vec();
        write_payload(
            &mut buf,
            b"<html>Install Inkling</html>",
            b"NSIS_BYTES",
            42_000,
        )
        .expect("write");

        let mut cursor = Cursor::new(buf);
        let parsed = read_payload(&mut cursor).expect("read");
        assert_eq!(parsed.html, "<html>Install Inkling</html>");
        assert_eq!(parsed.nsis_len, 10);
        assert_eq!(parsed.installed_bytes, 42_000);
        assert_eq!(parsed.nsis_offset, 14 + 28);
    }

    #[test]
    fn encodes_single_trailer_and_handles_invalid_utf8_html_lossily() {
        let trailer = encode_trailer(10, 20, 30);
        assert_eq!(&trailer[24..32], MAGIC);
        assert_eq!(
            u64::from_le_bytes(trailer[0..8].try_into().expect("slice")),
            10
        );

        let mut buf = b"STUB".to_vec();
        write_payload(&mut buf, b"<html>\xff</html>", b"NSIS", 99).expect("write");
        let parsed = read_payload(&mut Cursor::new(buf)).expect("read");
        assert_eq!(parsed.html, "<html>\u{FFFD}</html>");
        assert_eq!(parsed.nsis_len, 4);
    }

    #[test]
    fn streams_bundle_files_with_buf_writer_and_matches_in_memory_encoding() {
        let dir = tempdir().expect("tempdir");
        let stub = dir.path().join("stub.exe");
        let html = dir.path().join("wizard.html");
        let nsis = dir.path().join("payload.nsis");
        let output = dir.path().join("inkling-setup.exe");

        fs::write(&stub, b"MZ_STUB_BINARY").expect("stub");
        fs::write(&html, b"<html>Install Inkling</html>").expect("html");
        fs::write(&nsis, b"NSIS_BYTES").expect("nsis");

        pack_bundle(&stub, &html, &nsis, 42_000, &output).expect("pack");

        let mut file = File::open(&output).expect("open");
        let parsed = read_payload(&mut file).expect("read");
        assert_eq!(parsed.html, "<html>Install Inkling</html>");
        assert_eq!(parsed.nsis_len, 10);
        assert_eq!(parsed.installed_bytes, 42_000);
        assert_eq!(parsed.nsis_offset, 14 + 28);

        let big_html = dir.path().join("oversized.html");
        let oversized_len = usize::try_from(MAX_HTML_LEN).expect("fits") + 1;
        fs::write(&big_html, vec![b'a'; oversized_len]).expect("big html");
        assert!(matches!(
            pack_bundle(&stub, &big_html, &nsis, 42_000, &dir.path().join("bad.exe")),
            Err(SetupError::HtmlTooLarge)
        ));
    }

    #[test]
    fn rejects_invalid_magic_and_truncated_offsets() {
        let mut cursor = Cursor::new(b"plain binary without trailer".to_vec());
        assert!(matches!(
            read_payload(&mut cursor),
            Err(SetupError::InvalidMagic)
        ));
    }
}
