//! Zip-slip, zip-bomb, and archive boundary validation for portable Inkling backups.

use super::{
    MAX_ZIP_DECOMPRESSION_RATIO, MAX_ZIP_ENTRIES, MAX_ZIP_UNCOMPRESSED_BYTES,
    MIN_ZIP_RATIO_CHECK_BYTES, ZIP_CDFH_SIG, ZIP_EOCD_SIG,
};
use crate::SyncError;
use std::path::{Component, Path, PathBuf};

/// Verified metadata summary for an imported ZIP archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipArchiveSummary {
    pub entry_count: usize,
    pub total_compressed_bytes: u64,
    pub total_uncompressed_bytes: u64,
}

use inkling_core::text::has_windows_drive_prefix;

/// Validates an archive or manifest relative path against zip-slip traversal (`..`),
/// absolute paths, Windows drive prefixes, backslashes, and NUL bytes.
pub fn validate_archive_entry_path(raw: &str) -> Result<String, SyncError> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(SyncError::UnsafePath(raw.to_owned()));
    }
    let forward = raw.replace('\\', "/");
    if forward.starts_with('/') || has_windows_drive_prefix(&forward) {
        return Err(SyncError::UnsafePath(raw.to_owned()));
    }
    let mut normalized = PathBuf::new();
    for component in Path::new(&forward).components() {
        match component {
            Component::Normal(part) => normalized.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(SyncError::UnsafePath(raw.to_owned()));
            }
        }
    }
    let out = normalized.to_string_lossy().replace('\\', "/");
    if out.is_empty() {
        return Err(SyncError::UnsafePath(raw.to_owned()));
    }
    Ok(out)
}

fn find_zip_eocd(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 22 {
        return None;
    }
    let min_offset = bytes.len().saturating_sub(22 + usize::from(u16::MAX));
    let mut pos = bytes.len() - 22;
    loop {
        if bytes.get(pos..pos + 4) == Some(&ZIP_EOCD_SIG) {
            return Some(pos);
        }
        if pos == min_offset {
            return None;
        }
        pos -= 1;
    }
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Result<u16, SyncError> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| SyncError::InvalidArchive("truncated zip header".to_owned()))?;
    let arr: [u8; 2] = slice
        .try_into()
        .map_err(|_| SyncError::InvalidArchive("truncated zip header".to_owned()))?;
    Ok(u16::from_le_bytes(arr))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Result<u32, SyncError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| SyncError::InvalidArchive("truncated zip header".to_owned()))?;
    let arr: [u8; 4] = slice
        .try_into()
        .map_err(|_| SyncError::InvalidArchive("truncated zip header".to_owned()))?;
    Ok(u32::from_le_bytes(arr))
}

/// Validates a ZIP archive's Central Directory against entry-count caps, total uncompressed
/// size limits, decompression-bomb ratios, and zip-slip path traversal before extraction.
pub fn validate_zip_import_bytes(bytes: &[u8]) -> Result<ZipArchiveSummary, SyncError> {
    validate_zip_import_bytes_with_limits(
        bytes,
        MAX_ZIP_ENTRIES,
        MAX_ZIP_UNCOMPRESSED_BYTES,
        MAX_ZIP_DECOMPRESSION_RATIO,
    )
}

pub(super) fn validate_zip_import_bytes_with_limits(
    bytes: &[u8],
    max_entries: usize,
    max_total_uncompressed: u64,
    max_ratio: u64,
) -> Result<ZipArchiveSummary, SyncError> {
    let eocd_pos = find_zip_eocd(bytes)
        .ok_or_else(|| SyncError::InvalidArchive("missing zip central directory".to_owned()))?;
    let entry_count = usize::from(read_u16_le(bytes, eocd_pos + 10)?);
    if entry_count > max_entries {
        return Err(SyncError::ImportLimitExceeded(format!(
            "zip entry count {entry_count} exceeds limit of {max_entries}"
        )));
    }
    let cd_size = usize::try_from(read_u32_le(bytes, eocd_pos + 12)?)
        .map_err(|_| SyncError::InvalidArchive("central directory size overflow".to_owned()))?;
    let cd_offset = usize::try_from(read_u32_le(bytes, eocd_pos + 16)?)
        .map_err(|_| SyncError::InvalidArchive("central directory offset overflow".to_owned()))?;
    let cd_end = cd_offset
        .checked_add(cd_size)
        .ok_or_else(|| SyncError::InvalidArchive("central directory range overflow".to_owned()))?;
    if cd_end > eocd_pos {
        return Err(SyncError::InvalidArchive(
            "central directory extends past EOCD".to_owned(),
        ));
    }

    let mut pos = cd_offset;
    let mut total_compressed = 0_u64;
    let mut total_uncompressed = 0_u64;
    for _ in 0..entry_count {
        if bytes.get(pos..pos + 4) != Some(&ZIP_CDFH_SIG) {
            return Err(SyncError::InvalidArchive(
                "invalid central directory file header signature".to_owned(),
            ));
        }
        let compressed = u64::from(read_u32_le(bytes, pos + 20)?);
        let uncompressed = u64::from(read_u32_le(bytes, pos + 24)?);
        let name_len = usize::from(read_u16_le(bytes, pos + 28)?);
        let extra_len = usize::from(read_u16_le(bytes, pos + 30)?);
        let comment_len = usize::from(read_u16_le(bytes, pos + 32)?);

        let name_start = pos + 46;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or_else(|| SyncError::InvalidArchive("zip entry name overflow".to_owned()))?;
        let name_bytes = bytes
            .get(name_start..name_end)
            .ok_or_else(|| SyncError::InvalidArchive("truncated zip entry name".to_owned()))?;
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| SyncError::UnsafePath("non-utf8 zip entry name".to_owned()))?;
        let _ = validate_archive_entry_path(name)?;

        if uncompressed >= MIN_ZIP_RATIO_CHECK_BYTES
            && (compressed == 0 || uncompressed / compressed > max_ratio)
        {
            return Err(SyncError::ImportLimitExceeded(format!(
                "zip entry `{name}` decompression ratio exceeds {max_ratio}:1"
            )));
        }
        total_compressed = total_compressed.saturating_add(compressed);
        total_uncompressed = total_uncompressed
            .checked_add(uncompressed)
            .ok_or_else(|| {
                SyncError::ImportLimitExceeded("zip total uncompressed size overflow".to_owned())
            })?;
        if total_uncompressed > max_total_uncompressed {
            return Err(SyncError::ImportLimitExceeded(format!(
                "zip uncompressed bytes {total_uncompressed} exceed limit of {max_total_uncompressed}"
            )));
        }

        pos = name_end
            .checked_add(extra_len)
            .and_then(|p| p.checked_add(comment_len))
            .ok_or_else(|| SyncError::InvalidArchive("zip header offset overflow".to_owned()))?;
    }

    Ok(ZipArchiveSummary {
        entry_count,
        total_compressed_bytes: total_compressed,
        total_uncompressed_bytes: total_uncompressed,
    })
}
