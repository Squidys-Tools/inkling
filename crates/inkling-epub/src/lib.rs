//! Safe, bounded pure-Rust EPUB metadata, cover image, and plain-text extractor.
//! Enforces strict decompression caps and path-traversal checks against zip bombs
//! and malicious archive entries.

mod opf;
#[cfg(test)]
mod tests;

use opf::{append_stripped_xml_text, parse_opf, parse_rootfile_path};

use std::borrow::Cow;
use std::io::{BufReader, Cursor, Read, Seek};
use std::path::{Component, Path, PathBuf};
use thiserror::Error;
use zip::ZipArchive;

/// Maximum raw EPUB archive size accepted in memory (128 MiB).
pub const MAX_EPUB_ARCHIVE_BYTES: usize = 128 * 1024 * 1024;
/// Maximum ZIP entry count allowed inside an EPUB archive.
pub const MAX_ZIP_ENTRIES: usize = 10_000;
/// Maximum cumulative uncompressed bytes across all entries in an EPUB archive (256 MiB).
pub const MAX_TOTAL_UNCOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;
/// Maximum decompression ratio allowed for large EPUB entries.
pub const MAX_DECOMPRESSION_RATIO: u64 = 100;
/// Minimum uncompressed entry size (64 KiB) before enforcing the decompression ratio cap.
const MIN_RATIO_CHECK_UNCOMPRESSED_BYTES: u64 = 64 * 1024;
/// Maximum uncompressed bytes read from any single XML/HTML entry (4 MiB).
pub const MAX_TEXT_ENTRY_BYTES: u64 = 4 * 1024 * 1024;
/// Maximum uncompressed bytes read from a cover image entry (16 MiB).
pub const MAX_COVER_BYTES: u64 = 16 * 1024 * 1024;
/// Maximum total extracted plain text characters returned for indexing.
pub const MAX_EXTRACTED_CHARS: usize = 250_000;

#[derive(Debug, Error)]
pub enum EpubError {
    #[error("invalid epub archive: {0}")]
    Archive(#[from] zip::result::ZipError),
    #[error("i/o error reading epub: {0}")]
    Io(#[from] std::io::Error),
    #[error("epub archive exceeds size limit of {limit} bytes")]
    ArchiveTooLarge { limit: usize },
    #[error("epub archive contains {count} entries, exceeding limit of {limit}")]
    TooManyEntries { count: usize, limit: usize },
    #[error("epub total uncompressed size {total} exceeds limit of {limit} bytes")]
    TotalUncompressedTooLarge { total: u64, limit: u64 },
    #[error(
        "epub entry `{name}` has suspicious decompression ratio ({uncompressed} from {compressed} bytes)"
    )]
    DecompressionBomb {
        name: String,
        compressed: u64,
        uncompressed: u64,
    },
    #[error("missing required epub file: {0}")]
    MissingEntry(String),
    #[error("epub entry `{name}` exceeds size limit of {limit} bytes")]
    EntryTooLarge { name: String, limit: u64 },
    #[error("unsafe archive path: {0}")]
    UnsafePath(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EpubMetadata {
    pub title: Option<String>,
    pub author: Option<String>,
    pub publisher: Option<String>,
    pub language: Option<String>,
    pub description: Option<String>,
    pub isbn: Option<String>,
}

#[derive(Debug, Clone)]
pub struct EpubCover {
    pub mime_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ExtractedEpub {
    pub metadata: EpubMetadata,
    pub cover: Option<EpubCover>,
    pub text: String,
    pub chapter_count: usize,
}

/// Extracts metadata, optional cover image, and bounded plain text from EPUB bytes.
///
/// # Errors
/// Returns [`EpubError`] if the archive is malformed, missing its OPF manifest,
/// or violates archive safety limits.
pub fn extract_epub(bytes: &[u8]) -> Result<ExtractedEpub, EpubError> {
    if bytes.len() > MAX_EPUB_ARCHIVE_BYTES {
        return Err(EpubError::ArchiveTooLarge {
            limit: MAX_EPUB_ARCHIVE_BYTES,
        });
    }
    extract_epub_from_archive(ZipArchive::new(Cursor::new(bytes))?)
}

/// Streams an EPUB from any seekable [`Read`] source via [`BufReader`], extracting
/// metadata, optional cover image, and bounded plain text.
///
/// # Errors
/// Returns [`EpubError`] if the archive is malformed, missing its OPF manifest,
/// or violates archive safety limits.
pub fn extract_epub_from_reader<R: Read + Seek>(reader: R) -> Result<ExtractedEpub, EpubError> {
    extract_epub_from_archive(ZipArchive::new(BufReader::new(reader))?)
}

fn check_decompression_ratio(
    name: &str,
    compressed: u64,
    uncompressed: u64,
    max_ratio: u64,
) -> Result<(), EpubError> {
    if uncompressed < MIN_RATIO_CHECK_UNCOMPRESSED_BYTES {
        return Ok(());
    }
    if compressed == 0 || uncompressed / compressed > max_ratio {
        return Err(EpubError::DecompressionBomb {
            name: name.to_owned(),
            compressed,
            uncompressed,
        });
    }
    Ok(())
}

fn validate_archive_limits<R: Read + Seek>(
    archive: &ZipArchive<R>,
    max_entries: usize,
    max_total_uncompressed: u64,
    max_ratio: u64,
) -> Result<(), EpubError> {
    let meta = archive.metadata();
    let entry_count = meta.len();
    if entry_count > max_entries {
        return Err(EpubError::TooManyEntries {
            count: entry_count,
            limit: max_entries,
        });
    }
    let mut total_uncompressed = 0_u64;
    for idx in 0..entry_count {
        let entry = meta.entry(idx)?;
        let entry_name = entry.name()?;
        validate_archive_path(&entry_name)?;
        let uncompressed = entry.size();
        let compressed = entry.compressed_size();
        check_decompression_ratio(&entry_name, compressed, uncompressed, max_ratio)?;
        total_uncompressed = total_uncompressed.checked_add(uncompressed).ok_or(
            EpubError::TotalUncompressedTooLarge {
                total: u64::MAX,
                limit: max_total_uncompressed,
            },
        )?;
        if total_uncompressed > max_total_uncompressed {
            return Err(EpubError::TotalUncompressedTooLarge {
                total: total_uncompressed,
                limit: max_total_uncompressed,
            });
        }
    }
    Ok(())
}

fn extract_epub_from_archive<R: Read + Seek>(
    mut archive: ZipArchive<R>,
) -> Result<ExtractedEpub, EpubError> {
    validate_archive_limits(
        &archive,
        MAX_ZIP_ENTRIES,
        MAX_TOTAL_UNCOMPRESSED_BYTES,
        MAX_DECOMPRESSION_RATIO,
    )?;
    let container_xml =
        read_bounded_utf8(&mut archive, "META-INF/container.xml", MAX_TEXT_ENTRY_BYTES)?;
    let opf_path = parse_rootfile_path(&container_xml)
        .ok_or_else(|| EpubError::MissingEntry("OPF rootfile".to_owned()))?;
    let normalized_opf = sanitize_archive_path(&opf_path)?;
    let opf_dir = Path::new(&normalized_opf)
        .parent()
        .map_or_default(Path::to_path_buf);

    let opf_xml = read_bounded_utf8(&mut archive, &normalized_opf, MAX_TEXT_ENTRY_BYTES)?;
    let parsed = parse_opf(&opf_xml);

    let cover = if let Some(cover_item) = parsed.cover_item() {
        let cover_path = resolve_relative(&opf_dir, &cover_item.href)?;
        read_bounded_bytes(&mut archive, &cover_path, MAX_COVER_BYTES)
            .ok()
            .map(|cover_bytes| EpubCover {
                mime_type: cover_item.media_type.clone(),
                bytes: cover_bytes,
            })
    } else {
        None
    };

    let estimated_text_cap = parsed
        .spine
        .len()
        .saturating_mul(4096)
        .min(MAX_EXTRACTED_CHARS);
    let mut text = String::with_capacity(estimated_text_cap);
    let mut chapter_buf: Vec<u8> = Vec::with_capacity(16 * 1024);
    let mut chapter_count = 0_usize;
    for idref in &parsed.spine {
        if text.len() >= MAX_EXTRACTED_CHARS {
            break;
        }
        let Some(item) = parsed.manifest.get(idref) else {
            continue;
        };
        if !is_content_media_type(&item.media_type) {
            continue;
        }
        let Ok(chapter_path) = resolve_relative(&opf_dir, &item.href) else {
            continue;
        };
        if read_bounded_bytes_into(
            &mut archive,
            &chapter_path,
            MAX_TEXT_ENTRY_BYTES,
            &mut chapter_buf,
        )
        .is_err()
        {
            continue;
        }
        let html = String::from_utf8_lossy(&chapter_buf);
        if append_stripped_xml_text(&html, &mut text, MAX_EXTRACTED_CHARS) {
            chapter_count += 1;
        }
    }

    Ok(ExtractedEpub {
        metadata: parsed.metadata,
        cover,
        text,
        chapter_count,
    })
}

fn percent_decode(raw: &str) -> Cow<'_, str> {
    let bytes = raw.as_bytes();
    if !bytes.contains(&b'%') {
        return Cow::Borrowed(raw);
    }
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            decoded.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    match String::from_utf8(decoded) {
        Ok(valid) => Cow::Owned(valid),
        Err(err) => Cow::Owned(String::from_utf8_lossy(err.as_bytes()).into_owned()),
    }
}

const fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[must_use]
const fn has_windows_drive_prefix(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Fast-path validation for clean relative archive paths without percent-escapes,
/// backslashes, NUL bytes, leading/duplicate slashes, or `.`/`..` segments.
#[inline]
fn is_clean_canonical_archive_path(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    if bytes.is_empty() || bytes[0] == b'/' || bytes[bytes.len() - 1] == b'/' {
        return false;
    }
    if has_windows_drive_prefix(raw) {
        return false;
    }
    let mut seg_start = 0_usize;
    for (i, &b) in bytes.iter().enumerate() {
        if matches!(b, b'%' | b'\\' | b'\0') {
            return false;
        }
        if b == b'/' {
            let seg = &bytes[seg_start..i];
            if seg.is_empty() || seg == b"." || seg == b".." {
                return false;
            }
            seg_start = i + 1;
        }
    }
    let last = &bytes[seg_start..];
    !last.is_empty() && last != b"." && last != b".."
}

fn validate_archive_path(raw: &str) -> Result<(), EpubError> {
    if is_clean_canonical_archive_path(raw) {
        return Ok(());
    }
    let _ = sanitize_archive_path(raw)?;
    Ok(())
}

fn sanitize_archive_path(raw: &str) -> Result<String, EpubError> {
    if is_clean_canonical_archive_path(raw) {
        return Ok(raw.to_owned());
    }
    let decoded = percent_decode(raw);
    if decoded.contains('\0') {
        return Err(EpubError::UnsafePath(raw.to_owned()));
    }
    // Normalize Windows path separators before inspecting components so `..\`
    // and absolute/drive-prefixed paths are rejected on every OS.
    let forward = decoded.replace('\\', "/");
    if forward.starts_with('/') || has_windows_drive_prefix(&forward) {
        return Err(EpubError::UnsafePath(raw.to_owned()));
    }
    let mut normalized = PathBuf::new();
    for component in Path::new(&forward).components() {
        match component {
            Component::Normal(part) => normalized.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(EpubError::UnsafePath(raw.to_owned()));
            }
        }
    }
    let out = normalized.to_string_lossy().replace('\\', "/");
    if out.is_empty() {
        return Err(EpubError::UnsafePath(raw.to_owned()));
    }
    Ok(out)
}

fn resolve_relative(base_dir: &Path, href: &str) -> Result<String, EpubError> {
    let without_frag = href.split('#').next().unwrap_or(href);
    let without_query = without_frag.split('?').next().unwrap_or(without_frag);
    if is_clean_canonical_archive_path(without_query)
        && let Some(base_str) = base_dir.to_str()
    {
        if base_str.is_empty() {
            return Ok(without_query.to_owned());
        }
        let mut out = String::with_capacity(base_str.len() + 1 + without_query.len());
        out.push_str(base_str);
        out.push('/');
        out.push_str(without_query);
        return Ok(out);
    }
    let decoded = percent_decode(without_query).replace('\\', "/");
    if decoded.starts_with('/') || has_windows_drive_prefix(&decoded) {
        return Err(EpubError::UnsafePath(href.to_owned()));
    }
    let joined = base_dir.join(decoded);
    sanitize_archive_path(&joined.to_string_lossy())
}

#[must_use]
fn contains_ascii_ci(haystack: &str, needle: &str) -> bool {
    let needle_bytes = needle.as_bytes();
    if needle_bytes.is_empty() {
        return true;
    }
    haystack
        .as_bytes()
        .windows(needle_bytes.len())
        .any(|window| window.eq_ignore_ascii_case(needle_bytes))
}

#[must_use]
fn is_content_media_type(media_type: &str) -> bool {
    if media_type.len() >= 6
        && (media_type.as_bytes()[..6].eq_ignore_ascii_case(b"image/")
            || media_type.as_bytes()[..6].eq_ignore_ascii_case(b"audio/")
            || media_type.as_bytes()[..6].eq_ignore_ascii_case(b"video/"))
    {
        return false;
    }
    contains_ascii_ci(media_type, "html") || contains_ascii_ci(media_type, "xml")
}

fn read_bounded_bytes_into<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    limit: u64,
    out: &mut Vec<u8>,
) -> Result<(), EpubError> {
    let entry = archive
        .by_name(name)
        .map_err(|_| EpubError::MissingEntry(name.to_owned()))?;
    let declared_size = entry.size();
    let compressed_size = entry.compressed_size();
    if declared_size > limit {
        return Err(EpubError::EntryTooLarge {
            name: name.to_owned(),
            limit,
        });
    }
    check_decompression_ratio(
        name,
        compressed_size,
        declared_size,
        MAX_DECOMPRESSION_RATIO,
    )?;
    let prealloc = usize::try_from(declared_size).unwrap_or(0);
    out.clear();
    if out.capacity() < prealloc {
        out.reserve(prealloc - out.capacity());
    }
    let mut limited = entry.take(limit + 1);
    limited.read_to_end(out)?;
    let actual_size = u64::try_from(out.len()).unwrap_or(u64::MAX);
    if actual_size > limit {
        return Err(EpubError::EntryTooLarge {
            name: name.to_owned(),
            limit,
        });
    }
    check_decompression_ratio(name, compressed_size, actual_size, MAX_DECOMPRESSION_RATIO)?;
    Ok(())
}

fn read_bounded_bytes<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>, EpubError> {
    let mut out = Vec::new();
    read_bounded_bytes_into(archive, name, limit, &mut out)?;
    Ok(out)
}

fn read_bounded_utf8<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    limit: u64,
) -> Result<String, EpubError> {
    let bytes = read_bounded_bytes(archive, name, limit)?;
    Ok(match String::from_utf8(bytes) {
        Ok(valid) => valid,
        Err(err) => String::from_utf8_lossy(err.as_bytes()).into_owned(),
    })
}
