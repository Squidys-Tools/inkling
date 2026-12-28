//! Safe, bounded pure-Rust EPUB metadata, cover image, and plain-text extractor.
//! Enforces strict decompression caps and path-traversal checks against zip bombs
//! and malicious archive entries.

use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};
use std::borrow::Cow;
use std::collections::HashMap;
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
    archive: &mut ZipArchive<R>,
    max_entries: usize,
    max_total_uncompressed: u64,
    max_ratio: u64,
) -> Result<(), EpubError> {
    let entry_count = archive.len();
    if entry_count > max_entries {
        return Err(EpubError::TooManyEntries {
            count: entry_count,
            limit: max_entries,
        });
    }
    let mut total_uncompressed = 0_u64;
    for idx in 0..entry_count {
        let entry = archive.by_index_raw(idx)?;
        let entry_name = entry.name()?;
        let _ = sanitize_archive_path(&entry_name)?;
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
        &mut archive,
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
        let Ok(html) = read_bounded_utf8(&mut archive, &chapter_path, MAX_TEXT_ENTRY_BYTES) else {
            continue;
        };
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
fn has_windows_drive_prefix(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn sanitize_archive_path(raw: &str) -> Result<String, EpubError> {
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

fn read_bounded_bytes<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>, EpubError> {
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
    let mut limited = entry.take(limit + 1);
    let mut out = Vec::with_capacity(prealloc);
    limited.read_to_end(&mut out)?;
    let actual_size = u64::try_from(out.len()).unwrap_or(u64::MAX);
    if actual_size > limit {
        return Err(EpubError::EntryTooLarge {
            name: name.to_owned(),
            limit,
        });
    }
    check_decompression_ratio(name, compressed_size, actual_size, MAX_DECOMPRESSION_RATIO)?;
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

fn parse_rootfile_path(container_xml: &str) -> Option<String> {
    let mut reader = Reader::from_str(container_xml);
    loop {
        match reader.read_event() {
            Ok(Event::Empty(e) | Event::Start(e))
                if local_name(e.name().as_ref()) == "rootfile" =>
            {
                for attr in e.attributes().flatten() {
                    if attr.key.as_ref() == "full-path"
                        && let Ok(val) = attr.normalized_value(XmlVersion::default())
                    {
                        return Some(val.into_owned());
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    None
}

#[derive(Debug, Clone)]
struct ManifestItem {
    href: String,
    media_type: String,
}

#[derive(Debug, Default)]
struct ParsedOpf {
    metadata: EpubMetadata,
    manifest: HashMap<String, ManifestItem>,
    spine: Vec<String>,
    cover_meta_id: Option<String>,
    cover_property_id: Option<String>,
    first_image_id: Option<String>,
}

impl ParsedOpf {
    fn cover_item(&self) -> Option<&ManifestItem> {
        if let Some(id) = &self.cover_meta_id
            && let Some(item) = self.manifest.get(id)
        {
            return Some(item);
        }
        if let Some(id) = &self.cover_property_id
            && let Some(item) = self.manifest.get(id)
        {
            return Some(item);
        }
        self.first_image_id
            .as_deref()
            .and_then(|id| self.manifest.get(id))
    }
}

#[derive(Clone, Copy)]
enum MetadataTag {
    Title,
    Creator,
    Publisher,
    Language,
    Description,
    Identifier,
}

impl MetadataTag {
    #[must_use]
    fn from_local_name(name: &str) -> Option<Self> {
        match name {
            "title" => Some(Self::Title),
            "creator" => Some(Self::Creator),
            "publisher" => Some(Self::Publisher),
            "language" => Some(Self::Language),
            "description" => Some(Self::Description),
            "identifier" => Some(Self::Identifier),
            _ => None,
        }
    }
}

/// Counts `<item ...>` and `<itemref ...>` tags in OPF XML so manifest and spine
/// collections can be preallocated with exact capacity before parsing.
#[must_use]
fn count_opf_entries(opf_xml: &str) -> (usize, usize) {
    let bytes = opf_xml.as_bytes();
    let mut items = 0_usize;
    let mut itemrefs = 0_usize;
    let mut i = 0_usize;
    while i + 5 < bytes.len() {
        if bytes[i] == b'<' {
            let mut start = i + 1;
            // Skip optional XML namespace prefix (e.g. `<opf:item ...>`).
            while start < bytes.len()
                && (bytes[start].is_ascii_alphanumeric() || matches!(bytes[start], b'_' | b'-'))
            {
                start += 1;
            }
            let tag_start = if bytes.get(start) == Some(&b':') {
                start + 1
            } else {
                i + 1
            };
            if bytes.get(tag_start..tag_start + 7) == Some(b"itemref")
                && bytes
                    .get(tag_start + 7)
                    .is_some_and(|b| b.is_ascii_whitespace() || matches!(b, b'/' | b'>'))
            {
                itemrefs += 1;
                i = tag_start + 7;
                continue;
            }
            if bytes.get(tag_start..tag_start + 4) == Some(b"item")
                && bytes
                    .get(tag_start + 4)
                    .is_some_and(|b| b.is_ascii_whitespace() || matches!(b, b'/' | b'>'))
            {
                items += 1;
                i = tag_start + 4;
                continue;
            }
        }
        i += 1;
    }
    (items, itemrefs)
}

fn parse_opf(opf_xml: &str) -> ParsedOpf {
    let (item_count, spine_count) = count_opf_entries(opf_xml);
    let mut parsed = ParsedOpf {
        metadata: EpubMetadata::default(),
        manifest: HashMap::with_capacity(item_count),
        spine: Vec::with_capacity(spine_count),
        cover_meta_id: None,
        cover_property_id: None,
        first_image_id: None,
    };
    let mut reader = Reader::from_str(opf_xml);
    let mut current_tag: Option<MetadataTag> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let name = local_name(qname.as_ref());
                handle_opf_element(&mut parsed, name, &e);
                current_tag = MetadataTag::from_local_name(name);
            }
            Ok(Event::Empty(e)) => {
                let qname = e.name();
                let name = local_name(qname.as_ref());
                handle_opf_element(&mut parsed, name, &e);
            }
            Ok(Event::Text(e)) => {
                if let Some(tag) = current_tag {
                    let raw = e.xml_content(XmlVersion::default());
                    let trimmed = raw.trim();
                    if !trimmed.is_empty() {
                        match tag {
                            MetadataTag::Title if parsed.metadata.title.is_none() => {
                                parsed.metadata.title = Some(trimmed.to_owned());
                            }
                            MetadataTag::Creator if parsed.metadata.author.is_none() => {
                                parsed.metadata.author = Some(trimmed.to_owned());
                            }
                            MetadataTag::Publisher if parsed.metadata.publisher.is_none() => {
                                parsed.metadata.publisher = Some(trimmed.to_owned());
                            }
                            MetadataTag::Language if parsed.metadata.language.is_none() => {
                                parsed.metadata.language = Some(trimmed.to_owned());
                            }
                            MetadataTag::Description if parsed.metadata.description.is_none() => {
                                parsed.metadata.description = Some(trimmed.to_owned());
                            }
                            MetadataTag::Identifier if parsed.metadata.isbn.is_none() => {
                                let digits: String = trimmed
                                    .chars()
                                    .filter(|c| c.is_ascii_digit() || *c == 'X' || *c == 'x')
                                    .collect();
                                if digits.len() == 10 || digits.len() == 13 {
                                    parsed.metadata.isbn = Some(digits);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            Ok(Event::End(_)) => {
                current_tag = None;
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    parsed
}

fn handle_opf_element(
    parsed: &mut ParsedOpf,
    name: &str,
    elem: &quick_xml::events::BytesStart<'_>,
) {
    match name {
        "meta" => {
            let mut is_cover_meta = false;
            let mut content = None;
            for attr in elem.attributes().flatten() {
                let key = attr.key.as_ref();
                if let Ok(val) = attr.normalized_value(XmlVersion::default()) {
                    if key == "name" {
                        is_cover_meta = val.as_ref() == "cover";
                    } else if key == "content" {
                        content = Some(val.into_owned());
                    }
                }
            }
            if is_cover_meta {
                parsed.cover_meta_id = content;
            }
        }
        "item" => {
            let mut id = None;
            let mut href = None;
            let mut media_type = None;
            let mut is_cover_property = false;
            for attr in elem.attributes().flatten() {
                let key = attr.key.as_ref();
                if let Ok(val) = attr.normalized_value(XmlVersion::default()) {
                    match key {
                        "id" => id = Some(val.into_owned()),
                        "href" => href = Some(val.into_owned()),
                        "media-type" => media_type = Some(val.into_owned()),
                        "properties" => {
                            is_cover_property = val.split_whitespace().any(|p| p == "cover-image");
                        }
                        _ => {}
                    }
                }
            }
            if let (Some(id), Some(href), Some(media_type)) = (id, href, media_type) {
                if parsed.cover_property_id.is_none() && media_type.starts_with("image/") {
                    if is_cover_property {
                        parsed.cover_property_id = Some(id.clone());
                    } else if parsed.first_image_id.is_none() {
                        parsed.first_image_id = Some(id.clone());
                    }
                }
                parsed
                    .manifest
                    .insert(id, ManifestItem { href, media_type });
            }
        }
        "itemref" => {
            for attr in elem.attributes().flatten() {
                if attr.key.as_ref() == "idref"
                    && let Ok(val) = attr.normalized_value(XmlVersion::default())
                {
                    parsed.spine.push(val.into_owned());
                }
            }
        }
        _ => {}
    }
}

fn local_name(raw: &str) -> &str {
    raw.rsplit(':').next().unwrap_or(raw)
}

/// Strips XHTML/XML tags and streams visible text directly into `out` up to
/// `max_bytes`, returning `true` when at least one non-empty token was emitted.
fn append_stripped_xml_text(xml: &str, out: &mut String, max_bytes: usize) -> bool {
    let mut reader = Reader::from_str(xml);
    let mut in_skip = false;
    let mut chapter_has_text = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let tag = local_name(qname.as_ref());
                if tag.eq_ignore_ascii_case("script") || tag.eq_ignore_ascii_case("style") {
                    in_skip = true;
                }
            }
            Ok(Event::End(e)) => {
                let qname = e.name();
                let tag = local_name(qname.as_ref());
                if tag.eq_ignore_ascii_case("script") || tag.eq_ignore_ascii_case("style") {
                    in_skip = false;
                }
            }
            Ok(Event::Text(e)) if !in_skip => {
                let text = e.xml_content(XmlVersion::default());
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let sep = if chapter_has_text {
                    " "
                } else if out.is_empty() {
                    ""
                } else {
                    "\n\n"
                };
                let Some(remaining) = max_bytes.checked_sub(out.len() + sep.len()) else {
                    break;
                };
                if remaining == 0 {
                    break;
                }
                if trimmed.len() <= remaining {
                    out.push_str(sep);
                    out.push_str(trimmed);
                    chapter_has_text = true;
                } else {
                    let mut end = remaining;
                    while end > 0 && !trimmed.is_char_boundary(end) {
                        end -= 1;
                    }
                    if end > 0 {
                        out.push_str(sep);
                        out.push_str(&trimmed[..end]);
                        chapter_has_text = true;
                    }
                    break;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    chapter_has_text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn build_sample_epub() -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();

            zip.start_file("META-INF/container.xml", opts)
                .expect("start");
            zip.write_all(
                br#"<?xml version="1.0"?>
                <container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
                  <rootfiles>
                    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
                  </rootfiles>
                </container>"#,
            )
            .expect("write");

            zip.start_file("OEBPS/content.opf", opts).expect("start");
            zip.write_all(
                br#"<?xml version="1.0"?>
                <package xmlns="http://www.idpf.org/2007/opf" version="3.0">
                  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
                    <dc:title>The Art of Systems</dc:title>
                    <dc:creator>Ada Lovelace</dc:creator>
                    <dc:language>en</dc:language>
                    <dc:identifier>urn:isbn:978-0-13-110362-7</dc:identifier>
                  </metadata>
                  <manifest>
                    <item id="cov" href="cover.png" media-type="image/png" properties="cover-image"/>
                    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
                  </manifest>
                  <spine>
                    <itemref idref="ch1"/>
                  </spine>
                </package>"#,
            )
            .expect("write");

            zip.start_file("OEBPS/cover.png", opts).expect("start");
            zip.write_all(&[0x89, b'P', b'N', b'G']).expect("write");

            zip.start_file("OEBPS/ch1.xhtml", opts).expect("start");
            zip.write_all(
                br#"<html xmlns="http://www.w3.org/1999/xhtml">
                  <body><style>body{color:red}</style><h1>Chapter 1</h1><p>Hello EPUB world.</p></body>
                </html>"#,
            )
            .expect("write");

            zip.finish().expect("finish");
        }
        cursor.into_inner()
    }

    #[test]
    fn extracts_metadata_cover_and_chapter_text() {
        let epub = build_sample_epub();
        let extracted = extract_epub(&epub).expect("extract");
        assert_eq!(
            extracted.metadata.title.as_deref(),
            Some("The Art of Systems")
        );
        assert_eq!(extracted.metadata.author.as_deref(), Some("Ada Lovelace"));
        assert_eq!(extracted.metadata.isbn.as_deref(), Some("9780131103627"));
        assert_eq!(extracted.chapter_count, 1);
        assert!(extracted.text.contains("Hello EPUB world."));
        assert!(!extracted.text.contains("color:red"));
        let cover = extracted.cover.expect("cover");
        assert_eq!(cover.mime_type, "image/png");
        assert_eq!(cover.bytes, vec![0x89, b'P', b'N', b'G']);
    }

    #[test]
    fn rejects_path_traversal_in_archive_paths() {
        assert!(matches!(
            sanitize_archive_path("../etc/passwd"),
            Err(EpubError::UnsafePath(_))
        ));
    }

    #[test]
    fn percent_decodes_manifest_hrefs_and_normalizes_windows_backslashes() {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();

            zip.start_file("META-INF/container.xml", opts)
                .expect("start");
            zip.write_all(
                br#"<?xml version="1.0"?>
                <container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
                  <rootfiles>
                    <rootfile full-path="OEBPS\content.opf" media-type="application/oebps-package+xml"/>
                  </rootfiles>
                </container>"#,
            )
            .expect("write");

            zip.start_file("OEBPS/content.opf", opts).expect("start");
            zip.write_all(
                br#"<?xml version="1.0"?>
                <package xmlns="http://www.idpf.org/2007/opf" version="3.0">
                  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
                    <dc:title>Encoded Hrefs</dc:title>
                  </metadata>
                  <manifest>
                    <item id="cov" href="images\cover%20art.png" media-type="image/png" properties="cover-image"/>
                    <item id="ch1" href="text\Chapter%201.xhtml#start" media-type="application/xhtml+xml"/>
                  </manifest>
                  <spine>
                    <itemref idref="ch1"/>
                  </spine>
                </package>"#,
            )
            .expect("write");

            zip.start_file("OEBPS/images/cover art.png", opts)
                .expect("start");
            zip.write_all(&[0x89, b'P', b'N', b'G']).expect("write");

            zip.start_file("OEBPS/text/Chapter 1.xhtml", opts)
                .expect("start");
            zip.write_all(b"<html><body><p>Decoded chapter content.</p></body></html>")
                .expect("write");

            zip.finish().expect("finish");
        }

        let extracted = extract_epub(&cursor.into_inner()).expect("extract");
        assert_eq!(extracted.chapter_count, 1);
        assert!(extracted.text.contains("Decoded chapter content."));
        let cover = extracted.cover.expect("cover");
        assert_eq!(cover.bytes, vec![0x89, b'P', b'N', b'G']);

        // Traversal via backslashes or percent-encoding must still be rejected.
        for unsafe_path in [
            r"..\etc\passwd",
            "%2e%2e/etc/passwd",
            r"OEBPS\%2e%2e\%2e%2e\secret.txt",
        ] {
            assert!(
                matches!(
                    sanitize_archive_path(unsafe_path),
                    Err(EpubError::UnsafePath(_))
                ),
                "path={unsafe_path}"
            );
        }
    }

    #[test]
    fn falls_back_to_first_manifest_image_when_cover_metadata_is_absent() {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();

            zip.start_file("META-INF/container.xml", opts)
                .expect("start");
            zip.write_all(
                br#"<?xml version="1.0"?>
                <container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
                  <rootfiles>
                    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
                  </rootfiles>
                </container>"#,
            )
            .expect("write");

            zip.start_file("OEBPS/content.opf", opts).expect("start");
            zip.write_all(
                br#"<?xml version="1.0"?>
                <package xmlns="http://www.idpf.org/2007/opf" version="2.0">
                  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
                    <dc:title>No Cover Meta</dc:title>
                  </metadata>
                  <manifest>
                    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
                    <item id="first-img" href="images/first.jpg" media-type="image/jpeg"/>
                    <item id="second-img" href="images/second.png" media-type="image/png"/>
                  </manifest>
                  <spine>
                    <itemref idref="ch1"/>
                  </spine>
                </package>"#,
            )
            .expect("write");

            zip.start_file("OEBPS/ch1.xhtml", opts).expect("start");
            zip.write_all(b"<html><body><p>Chapter text.</p></body></html>")
                .expect("write");
            zip.start_file("OEBPS/images/first.jpg", opts)
                .expect("start");
            zip.write_all(&[0xFF, 0xD8, 0xFF, 0xE0]).expect("write");
            zip.start_file("OEBPS/images/second.png", opts)
                .expect("start");
            zip.write_all(&[0x89, b'P', b'N', b'G']).expect("write");

            zip.finish().expect("finish");
        }

        let extracted = extract_epub(&cursor.into_inner()).expect("extract");
        let cover = extracted.cover.expect("fallback cover");
        assert_eq!(cover.mime_type, "image/jpeg");
        assert_eq!(cover.bytes, vec![0xFF, 0xD8, 0xFF, 0xE0]);
    }

    #[test]
    fn streams_epub_via_buf_reader_and_skips_non_content_spine_entries() {
        let epub = build_sample_epub();
        let from_slice = extract_epub(&epub).expect("slice");
        let from_reader = extract_epub_from_reader(Cursor::new(&epub)).expect("reader");
        assert_eq!(from_reader.metadata, from_slice.metadata);
        assert_eq!(from_reader.text, from_slice.text);
        assert_eq!(from_reader.chapter_count, from_slice.chapter_count);

        assert!(is_content_media_type("application/xhtml+xml"));
        assert!(is_content_media_type("text/html"));
        assert!(!is_content_media_type("image/svg+xml"));
        assert!(!is_content_media_type("text/css"));
        assert!(!is_content_media_type("audio/mpeg"));
    }

    #[test]
    fn preallocates_opf_manifest_and_spine_with_exact_entry_counts() {
        let opf = r#"<?xml version="1.0"?>
            <opf:package xmlns:opf="http://www.idpf.org/2007/opf" version="3.0">
              <opf:manifest>
                <opf:item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
                <opf:item id="c2" href="ch2.xhtml" media-type="application/xhtml+xml"/>
                <opf:item id="img" href="cover.png" media-type="image/png" properties="cover-image"/>
              </opf:manifest>
              <opf:spine>
                <opf:itemref idref="c1"/>
                <opf:itemref idref="c2"/>
              </opf:spine>
            </opf:package>"#;
        assert_eq!(count_opf_entries(opf), (3, 2));
        let parsed = parse_opf(opf);
        assert_eq!(parsed.manifest.len(), 3);
        assert_eq!(parsed.spine.len(), 2);
        assert!(parsed.manifest.capacity() >= 3);
        assert!(parsed.spine.capacity() >= 2);
    }

    #[test]
    fn short_circuits_cover_lookup_with_meta_then_property_then_first_image_priority() {
        let opf_meta = r#"<package version="2.0">
            <metadata><meta name="cover" content="explicit-meta"/></metadata>
            <manifest>
                <item id="first-img" href="first.jpg" media-type="image/jpeg"/>
                <item id="prop-cov" href="prop.png" media-type="image/png" properties="cover-image"/>
                <item id="explicit-meta" href="meta.webp" media-type="image/webp"/>
            </manifest>
        </package>"#;
        let parsed_meta = parse_opf(opf_meta);
        assert_eq!(
            parsed_meta.cover_item().map(|item| item.href.as_str()),
            Some("meta.webp")
        );

        let opf_prop = r#"<package version="3.0">
            <manifest>
                <item id="first-img" href="first.jpg" media-type="image/jpeg"/>
                <item id="prop-cov" href="prop.png" media-type="image/png" properties="cover-image"/>
                <item id="later-cov" href="later.png" media-type="image/png" properties="cover-image"/>
            </manifest>
        </package>"#;
        let parsed_prop = parse_opf(opf_prop);
        assert_eq!(
            parsed_prop.cover_item().map(|item| item.href.as_str()),
            Some("prop.png")
        );
    }

    #[test]
    fn streams_xhtml_chapter_stripping_in_single_pass_with_utf8_budget_bound() {
        let mut out = String::with_capacity(64);
        let ch1 = "<html><body><style>.x{}</style><script>bad()</script><h1>Ch 1</h1><p>Hello 🦀 world</p></body></html>";
        let ch2 = "<html><body><p>Second chapter content here</p></body></html>";

        assert!(append_stripped_xml_text(ch1, &mut out, 100));
        assert_eq!(out, "Ch 1 Hello 🦀 world");
        assert!(append_stripped_xml_text(ch2, &mut out, 30));
        assert!(out.len() <= 30);
        assert!(out.starts_with("Ch 1 Hello 🦀 world\n\nSecond"));
        assert!(!out.contains("bad()"));
        assert!(matches!(
            percent_decode("OEBPS/ch1.xhtml"),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn rejects_zip_bomb_decompression_ratio_entry_count_and_total_uncompressed_caps() {
        let mut bomb_cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut bomb_cursor);
            let opts = SimpleFileOptions::default();
            zip.start_file("OEBPS/bomb.xhtml", opts).expect("start");
            // 256 KiB of zeros deflates to a few hundred bytes (> 500:1 ratio).
            zip.write_all(&vec![0u8; 256 * 1024]).expect("write");
            zip.finish().expect("finish");
        }
        let bomb_bytes = bomb_cursor.into_inner();
        assert!(matches!(
            extract_epub(&bomb_bytes),
            Err(EpubError::DecompressionBomb { .. })
        ));

        let sample = build_sample_epub();
        let mut archive = ZipArchive::new(Cursor::new(&sample)).expect("archive");
        assert!(matches!(
            validate_archive_limits(
                &mut archive,
                2,
                MAX_TOTAL_UNCOMPRESSED_BYTES,
                MAX_DECOMPRESSION_RATIO
            ),
            Err(EpubError::TooManyEntries { count: 4, limit: 2 })
        ));
        assert!(matches!(
            validate_archive_limits(&mut archive, MAX_ZIP_ENTRIES, 32, MAX_DECOMPRESSION_RATIO),
            Err(EpubError::TotalUncompressedTooLarge { limit: 32, .. })
        ));
    }

    #[test]
    fn rejects_zip_slip_traversal_and_absolute_paths_inside_epub_archives() {
        for bad in [
            "/etc/passwd",
            r"\Windows\System32\cmd.exe",
            "C:/Users/secret.txt",
            r"C:\Users\secret.txt",
            "OEBPS/../../escape.txt",
        ] {
            assert!(
                matches!(sanitize_archive_path(bad), Err(EpubError::UnsafePath(_))),
                "bad={bad}"
            );
        }
        assert!(matches!(
            resolve_relative(Path::new("OEBPS"), "/etc/passwd"),
            Err(EpubError::UnsafePath(_))
        ));

        for entry_name in ["../escape.txt", "/etc/passwd"] {
            let mut cursor = Cursor::new(Vec::new());
            {
                let mut zip = zip::ZipWriter::new(&mut cursor);
                let opts = SimpleFileOptions::default();
                zip.start_file(entry_name, opts).expect("start");
                zip.write_all(b"evil").expect("write");
                zip.finish().expect("finish");
            }
            assert!(
                matches!(
                    extract_epub(&cursor.into_inner()),
                    Err(EpubError::UnsafePath(_))
                ),
                "entry={entry_name}"
            );
        }
    }
}
