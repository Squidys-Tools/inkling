//! Safe, bounded pure-Rust EPUB metadata, cover image, and plain-text extractor.
//! Enforces strict decompression caps and path-traversal checks against zip bombs
//! and malicious archive entries.

use quick_xml::Reader;
use quick_xml::events::Event;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use thiserror::Error;
use zip::ZipArchive;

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
    let mut archive = ZipArchive::new(Cursor::new(bytes))?;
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

    let mut text = String::new();
    let mut chapter_count = 0_usize;
    for idref in &parsed.spine {
        if text.len() >= MAX_EXTRACTED_CHARS {
            break;
        }
        let Some(item) = parsed.manifest.get(idref) else {
            continue;
        };
        if !item.media_type.contains("html") && !item.media_type.contains("xml") {
            continue;
        }
        let Ok(chapter_path) = resolve_relative(&opf_dir, &item.href) else {
            continue;
        };
        let Ok(html) = read_bounded_utf8(&mut archive, &chapter_path, MAX_TEXT_ENTRY_BYTES) else {
            continue;
        };
        let plain = strip_xml_text(&html);
        if !plain.is_empty() {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            let remaining = MAX_EXTRACTED_CHARS.saturating_sub(text.len());
            if plain.len() <= remaining {
                text.push_str(&plain);
            } else {
                let mut end = remaining;
                while end > 0 && !plain.is_char_boundary(end) {
                    end -= 1;
                }
                text.push_str(&plain[..end]);
            }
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

fn sanitize_archive_path(raw: &str) -> Result<String, EpubError> {
    let mut normalized = PathBuf::new();
    for component in Path::new(raw.trim_start_matches('/')).components() {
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
    let clean_href = href.split('#').next().unwrap_or(href);
    let joined = base_dir.join(clean_href);
    sanitize_archive_path(&joined.to_string_lossy())
}

fn read_bounded_bytes(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
    limit: u64,
) -> Result<Vec<u8>, EpubError> {
    let entry = archive
        .by_name(name)
        .map_err(|_| EpubError::MissingEntry(name.to_owned()))?;
    if entry.size() > limit {
        return Err(EpubError::EntryTooLarge {
            name: name.to_owned(),
            limit,
        });
    }
    let mut limited = entry.take(limit + 1);
    let mut out = Vec::new();
    limited.read_to_end(&mut out)?;
    if u64::try_from(out.len()).unwrap_or(u64::MAX) > limit {
        return Err(EpubError::EntryTooLarge {
            name: name.to_owned(),
            limit,
        });
    }
    Ok(out)
}

fn read_bounded_utf8(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
    limit: u64,
) -> Result<String, EpubError> {
    let bytes = read_bounded_bytes(archive, name, limit)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn parse_rootfile_path(container_xml: &str) -> Option<String> {
    let mut reader = Reader::from_str(container_xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Empty(e) | Event::Start(e))
                if local_name(e.name().as_ref()) == b"rootfile" =>
            {
                for attr in e.attributes().flatten() {
                    if attr.key.as_ref() == b"full-path"
                        && let Ok(val) = attr.unescape_value()
                    {
                        return Some(val.into_owned());
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    None
}

#[derive(Debug, Clone)]
struct ManifestItem {
    href: String,
    media_type: String,
    is_cover_property: bool,
}

#[derive(Debug, Default)]
struct ParsedOpf {
    metadata: EpubMetadata,
    manifest: HashMap<String, ManifestItem>,
    spine: Vec<String>,
    cover_meta_id: Option<String>,
}

impl ParsedOpf {
    fn cover_item(&self) -> Option<&ManifestItem> {
        if let Some(id) = &self.cover_meta_id
            && let Some(item) = self.manifest.get(id)
        {
            return Some(item);
        }
        self.manifest
            .values()
            .find(|item| item.is_cover_property && item.media_type.starts_with("image/"))
    }
}

fn parse_opf(opf_xml: &str) -> ParsedOpf {
    let mut parsed = ParsedOpf::default();
    let mut reader = Reader::from_str(opf_xml);
    let mut buf = Vec::new();
    let mut current_tag: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = String::from_utf8_lossy(local_name(e.name().as_ref())).into_owned();
                handle_opf_element(&mut parsed, &name, &e);
                current_tag = Some(name);
            }
            Ok(Event::Empty(e)) => {
                let name = String::from_utf8_lossy(local_name(e.name().as_ref())).into_owned();
                handle_opf_element(&mut parsed, &name, &e);
            }
            Ok(Event::Text(e)) => {
                if let Some(tag) = current_tag.as_deref()
                    && let Ok(raw) = e.unescape()
                {
                    let trimmed = raw.trim();
                    if !trimmed.is_empty() {
                        match tag {
                            "title" if parsed.metadata.title.is_none() => {
                                parsed.metadata.title = Some(trimmed.to_owned());
                            }
                            "creator" if parsed.metadata.author.is_none() => {
                                parsed.metadata.author = Some(trimmed.to_owned());
                            }
                            "publisher" if parsed.metadata.publisher.is_none() => {
                                parsed.metadata.publisher = Some(trimmed.to_owned());
                            }
                            "language" if parsed.metadata.language.is_none() => {
                                parsed.metadata.language = Some(trimmed.to_owned());
                            }
                            "description" if parsed.metadata.description.is_none() => {
                                parsed.metadata.description = Some(trimmed.to_owned());
                            }
                            "identifier" if parsed.metadata.isbn.is_none() => {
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
        buf.clear();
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
            let mut meta_name = None;
            let mut content = None;
            for attr in elem.attributes().flatten() {
                let key = attr.key.as_ref();
                if let Ok(val) = attr.unescape_value() {
                    if key == b"name" {
                        meta_name = Some(val.into_owned());
                    } else if key == b"content" {
                        content = Some(val.into_owned());
                    }
                }
            }
            if meta_name.as_deref() == Some("cover") {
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
                if let Ok(val) = attr.unescape_value() {
                    match key {
                        b"id" => id = Some(val.into_owned()),
                        b"href" => href = Some(val.into_owned()),
                        b"media-type" => media_type = Some(val.into_owned()),
                        b"properties" => {
                            is_cover_property = val.split_whitespace().any(|p| p == "cover-image");
                        }
                        _ => {}
                    }
                }
            }
            if let (Some(id), Some(href), Some(media_type)) = (id, href, media_type) {
                parsed.manifest.insert(
                    id,
                    ManifestItem {
                        href,
                        media_type,
                        is_cover_property,
                    },
                );
            }
        }
        "itemref" => {
            for attr in elem.attributes().flatten() {
                if attr.key.as_ref() == b"idref"
                    && let Ok(val) = attr.unescape_value()
                {
                    parsed.spine.push(val.into_owned());
                }
            }
        }
        _ => {}
    }
}

fn local_name(raw: &[u8]) -> &[u8] {
    raw.rsplit(|&b| b == b':').next().unwrap_or(raw)
}

fn strip_xml_text(xml: &str) -> String {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut out = String::new();
    let mut in_skip = false;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let tag = local_name(qname.as_ref());
                if tag.eq_ignore_ascii_case(b"script") || tag.eq_ignore_ascii_case(b"style") {
                    in_skip = true;
                }
            }
            Ok(Event::End(e)) => {
                let qname = e.name();
                let tag = local_name(qname.as_ref());
                if tag.eq_ignore_ascii_case(b"script") || tag.eq_ignore_ascii_case(b"style") {
                    in_skip = false;
                }
            }
            Ok(Event::Text(e)) if !in_skip => {
                if let Ok(text) = e.unescape() {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        if !out.is_empty() {
                            out.push(' ');
                        }
                        out.push_str(trimmed);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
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
}
