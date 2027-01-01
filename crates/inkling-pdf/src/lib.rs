//! Pure-Rust PDF crate: metadata, page counts, bounded text extraction and drawing pages.

mod pages;

pub use pages::{Drawn, Pages};

use lopdf::{Document, Object};
use std::io::{BufReader, Read};
use std::panic::{AssertUnwindSafe, catch_unwind};
use thiserror::Error;

/// Maximum PDF bytes accepted for in-memory inspection (64 MiB).
pub const MAX_PDF_BYTES: usize = 64 * 1024 * 1024;
/// Maximum PDF page count accepted before text extraction.
pub const MAX_PDF_PAGES: usize = 2_000;
/// Maximum indirect PDF object count accepted to mitigate xref/object bombs.
pub const MAX_PDF_OBJECTS: usize = 250_000;
/// Maximum raw byte length decoded for a single PDF metadata string.
pub const MAX_PDF_METADATA_BYTES: usize = 4_096;
/// Maximum extracted characters returned for indexing.
pub const MAX_PDF_CHARS: usize = 250_000;
/// Maximum number of textless pages whose pictures are returned for OCR.
pub const MAX_SCANNED_PAGES: usize = 100;

#[derive(Debug, Error)]
pub enum PdfError {
    #[error("pdf file exceeds maximum size of {limit} bytes")]
    TooLarge { limit: usize },
    #[error("pdf page count {count} exceeds maximum of {limit}")]
    TooManyPages { count: usize, limit: usize },
    #[error("pdf object count {count} exceeds maximum of {limit}")]
    TooManyObjects { count: usize, limit: usize },
    #[error("failed to parse pdf: {0}")]
    Parse(#[from] lopdf::Error),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PdfMetadata {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub page_count: u32,
}

#[derive(Debug, Clone, Default)]
pub struct ExtractedPdf {
    pub metadata: PdfMetadata,
    pub text: String,
    /// The JPEG picture of each page that has no text of its own, in page order, so a
    /// scan can be read by OCR. Other image encodings are not returned.
    pub scanned_pages: Vec<Vec<u8>>,
}

/// Reads a bounded PDF from any [`Read`] stream and extracts metadata and text.
///
/// Buffers through [`BufReader`] and enforces [`MAX_PDF_BYTES`] before parsing.
///
/// # Errors
/// Returns [`PdfError`] if reading fails, the PDF exceeds [`MAX_PDF_BYTES`], or parsing fails.
pub fn extract_pdf_from_reader<R: Read>(reader: R) -> Result<ExtractedPdf, PdfError> {
    const INITIAL_READ_CAP: usize = 64 * 1024;
    let buffered = BufReader::new(reader);
    let mut bytes = Vec::with_capacity(INITIAL_READ_CAP);
    buffered
        .take((MAX_PDF_BYTES as u64) + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| PdfError::Parse(lopdf::Error::IO(err)))?;
    if bytes.len() > MAX_PDF_BYTES {
        return Err(PdfError::TooLarge {
            limit: MAX_PDF_BYTES,
        });
    }
    extract_pdf(&bytes)
}

/// Extracts PDF metadata, page count, and bounded searchable text from raw PDF bytes.
///
/// Unreadable or corrupt individual page streams are skipped gracefully rather than
/// aborting extraction for the rest of the document.
///
/// # Errors
/// Returns [`PdfError`] if the PDF exceeds [`MAX_PDF_BYTES`] or fails to parse.
pub fn extract_pdf(bytes: &[u8]) -> Result<ExtractedPdf, PdfError> {
    extract_pdf_with_limits(bytes, MAX_PDF_BYTES, MAX_PDF_PAGES, MAX_PDF_CHARS)
}

#[cfg(test)]
fn extract_pdf_with_budget(bytes: &[u8], max_chars: usize) -> Result<ExtractedPdf, PdfError> {
    extract_pdf_with_limits(bytes, MAX_PDF_BYTES, MAX_PDF_PAGES, max_chars)
}

/// Extracts PDF metadata and searchable text while enforcing explicit safety limits.
///
/// Bounds input byte size, page count, object count, and extracted characters against parser bombs.
///
/// # Errors
/// Returns [`PdfError`] if the PDF exceeds any configured limit or fails to parse.
pub fn extract_pdf_with_limits(
    bytes: &[u8],
    max_bytes: usize,
    max_pages: usize,
    max_chars: usize,
) -> Result<ExtractedPdf, PdfError> {
    if bytes.len() > max_bytes {
        return Err(PdfError::TooLarge { limit: max_bytes });
    }
    let doc = Document::load_mem(bytes)?;
    if doc.objects.len() > MAX_PDF_OBJECTS {
        return Err(PdfError::TooManyObjects {
            count: doc.objects.len(),
            limit: MAX_PDF_OBJECTS,
        });
    }
    let pages = doc.get_pages();
    if pages.len() > max_pages {
        return Err(PdfError::TooManyPages {
            count: pages.len(),
            limit: max_pages,
        });
    }
    let page_count = u32::try_from(pages.len()).unwrap_or(u32::MAX);
    let metadata = extract_pdf_metadata(&doc, page_count);

    let estimated_text_cap = pages.len().saturating_mul(2048).min(max_chars);
    let mut text = String::with_capacity(estimated_text_cap);
    let mut scanned_pages = Vec::new();
    // Pages can share one picture, so the copies are bounded as well as the count.
    let mut scanned_bytes = 0_usize;
    // `Document::get_pages` returns a sorted `BTreeMap<u32, ObjectId>`, so iterating
    // it preserves ascending page order without an intermediate `Vec`.
    for (&page_num, &page_id) in &pages {
        if text.len() >= max_chars {
            break;
        }
        let extracted = catch_unwind(AssertUnwindSafe(|| doc.extract_text(&[page_num])))
            .ok()
            .and_then(Result::ok);
        let before = text.len();
        let full = extracted.is_some_and(|page_text| {
            append_cleaned_pdf_text_bounded(&mut text, &page_text, max_chars)
        });
        if full {
            break;
        }
        if text.len() == before
            && scanned_pages.len() < MAX_SCANNED_PAGES
            && let Some(picture) = page_jpeg(&doc, page_id)
            && scanned_bytes + picture.len() <= max_bytes
        {
            scanned_bytes += picture.len();
            scanned_pages.push(picture.to_vec());
        }
    }

    Ok(ExtractedPdf {
        metadata,
        text,
        scanned_pages,
    })
}

fn extract_pdf_metadata(doc: &Document, page_count: u32) -> PdfMetadata {
    let mut metadata = PdfMetadata {
        page_count,
        ..Default::default()
    };
    if let Ok(info_ref) = doc.trailer.get(b"Info")
        && let Ok(info_dict) = doc.dereference(info_ref).and_then(|(_, obj)| obj.as_dict())
    {
        metadata.title = read_pdf_string(info_dict.get(b"Title").ok());
        metadata.author = read_pdf_string(info_dict.get(b"Author").ok());
        metadata.subject = read_pdf_string(info_dict.get(b"Subject").ok());
    }
    metadata
}

/// The largest JPEG drawn on a page, which on a scanned page is the page itself.
fn page_jpeg(doc: &Document, page_id: lopdf::ObjectId) -> Option<&[u8]> {
    let images = catch_unwind(AssertUnwindSafe(|| doc.get_page_images(page_id)))
        .ok()?
        .ok()?;
    images
        .into_iter()
        .filter(|image| {
            image
                .filters
                .as_ref()
                .is_some_and(|filters| filters == &["DCTDecode"])
        })
        .max_by_key(|image| image.width.saturating_mul(image.height))
        .map(|image| image.content)
}

#[must_use]
const fn is_kept_metadata_char(ch: char) -> bool {
    ch != '\0' && (!ch.is_control() || ch.is_whitespace())
}

fn trim_in_place(buf: &mut String) {
    let trimmed_end = buf.trim_end().len();
    buf.truncate(trimmed_end);
    let leading = buf.len() - buf.trim_start().len();
    if leading > 0 {
        buf.drain(..leading);
    }
}

fn decode_utf16_metadata(bytes: &[u8], from_pair: fn([u8; 2]) -> u16) -> Option<String> {
    let (pairs, _) = bytes.as_chunks::<2>();
    let mut cleaned = String::with_capacity(pairs.len());
    for decoded in char::decode_utf16(pairs.iter().map(|&pair| from_pair(pair))) {
        let ch = decoded.unwrap_or(char::REPLACEMENT_CHARACTER);
        if is_kept_metadata_char(ch) {
            cleaned.push(ch);
        }
    }
    trim_in_place(&mut cleaned);
    (!cleaned.is_empty()).then_some(cleaned)
}

fn read_pdf_string(obj: Option<&Object>) -> Option<String> {
    let Object::String(raw_bytes, _) = obj? else {
        return None;
    };
    let bytes = &raw_bytes[..raw_bytes.len().min(MAX_PDF_METADATA_BYTES)];
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16_metadata(rest, u16::from_be_bytes);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16_metadata(rest, u16::from_le_bytes);
    }
    let decoded = String::from_utf8_lossy(bytes);
    if decoded.chars().all(is_kept_metadata_char) {
        let trimmed = decoded.trim();
        return (!trimmed.is_empty()).then(|| trimmed.to_owned());
    }
    let mut cleaned = String::with_capacity(decoded.len());
    for ch in decoded.chars().filter(|&ch| is_kept_metadata_char(ch)) {
        cleaned.push(ch);
    }
    trim_in_place(&mut cleaned);
    (!cleaned.is_empty()).then_some(cleaned)
}

/// ASCII fast path for [`append_cleaned_pdf_text_bounded`] pushing whole printable word slices.
fn append_cleaned_pdf_text_bounded_ascii(out: &mut String, raw: &str, max_bytes: usize) -> bool {
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut page_has_content = false;
    let mut line_has_content = false;
    let mut pending_space = false;
    let mut pending_newlines = 0_u8;
    let mut i = 0_usize;

    while i < len {
        let b = bytes[i];
        if b == b'\r' {
            if line_has_content {
                pending_newlines = 1;
                line_has_content = false;
            } else if page_has_content {
                pending_newlines = 2;
            }
            pending_space = false;
            i += 1;
            while i < len
                && ((bytes[i] < 0x20 && !matches!(bytes[i], b'\n' | b'\r' | b'\t'))
                    || bytes[i] == 0x7F)
            {
                i += 1;
            }
            if i < len && bytes[i] == b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'\n' {
            if line_has_content {
                pending_newlines = 1;
                line_has_content = false;
            } else if page_has_content {
                pending_newlines = 2;
            }
            pending_space = false;
            i += 1;
            continue;
        }
        if b == b' ' || b == b'\t' {
            if line_has_content {
                pending_space = true;
            }
            i += 1;
            while i < len && (bytes[i] == b' ' || bytes[i] == b'\t') {
                i += 1;
            }
            continue;
        }
        if b < 0x20 || b == 0x7F {
            i += 1;
            continue;
        }

        let start = i;
        i += 1;
        while i < len && bytes[i] > 0x20 && bytes[i] != 0x7F {
            i += 1;
        }

        let sep: &str = if !page_has_content {
            if out.is_empty() { "" } else { "\n\n" }
        } else if !line_has_content {
            if pending_newlines >= 2 { "\n\n" } else { "\n" }
        } else if pending_space {
            " "
        } else {
            ""
        };

        let word_len = i - start;
        let needed = sep.len() + word_len;
        if out.len().saturating_add(needed) > max_bytes {
            if out.len().saturating_add(sep.len()) >= max_bytes {
                return true;
            }
            let avail = max_bytes - out.len() - sep.len();
            if avail > 0 {
                out.push_str(sep);
                out.push_str(&raw[start..start + avail]);
            }
            return true;
        }
        out.push_str(sep);
        out.push_str(&raw[start..i]);
        page_has_content = true;
        line_has_content = true;
        pending_space = false;
        pending_newlines = 0;
    }

    out.len() >= max_bytes
}

/// Streams cleaned PDF text directly into `out` up to `max_bytes`, returning `true`
/// when the byte budget was exhausted and remaining pages can be skipped.
fn append_cleaned_pdf_text_bounded(out: &mut String, raw: &str, max_bytes: usize) -> bool {
    if raw.is_ascii() {
        return append_cleaned_pdf_text_bounded_ascii(out, raw, max_bytes);
    }
    let mut page_has_content = false;
    let mut line_has_content = false;
    let mut pending_space = false;
    let mut pending_newlines = 0_u8;
    let mut prev_was_cr = false;

    for ch in raw.chars() {
        if ch == '\0' || (ch.is_control() && !matches!(ch, '\n' | '\r' | '\t')) {
            continue;
        }
        if ch == '\r' {
            if line_has_content {
                pending_newlines = 1;
                line_has_content = false;
            } else if page_has_content {
                pending_newlines = 2;
            }
            pending_space = false;
            prev_was_cr = true;
            continue;
        }
        if ch == '\n' {
            if prev_was_cr {
                prev_was_cr = false;
                continue;
            }
            if line_has_content {
                pending_newlines = 1;
                line_has_content = false;
            } else if page_has_content {
                pending_newlines = 2;
            }
            pending_space = false;
            continue;
        }
        prev_was_cr = false;
        if ch.is_whitespace() {
            if line_has_content {
                pending_space = true;
            }
            continue;
        }

        let sep: &str = if !page_has_content {
            if out.is_empty() { "" } else { "\n\n" }
        } else if !line_has_content {
            if pending_newlines >= 2 { "\n\n" } else { "\n" }
        } else if pending_space {
            " "
        } else {
            ""
        };

        if out.len() + sep.len() + ch.len_utf8() > max_bytes {
            return true;
        }
        out.push_str(sep);
        out.push(ch);
        page_has_content = true;
        line_has_content = true;
        pending_space = false;
        pending_newlines = 0;
    }

    out.len() >= max_bytes
}

/// Strips NUL and non-whitespace control characters, normalizes line endings,
/// collapses runs of horizontal whitespace, and limits consecutive blank lines
/// to a single empty line.
#[must_use]
pub fn clean_pdf_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    append_cleaned_pdf_text_bounded(&mut out, raw, usize::MAX);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::content::{Content, Operation};
    use lopdf::{Dictionary, Stream, StringFormat, dictionary};

    fn utf16be_pdf_string(text: &str) -> Object {
        let mut bytes = vec![0xFE, 0xFF];
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&unit.to_be_bytes());
        }
        Object::String(bytes, StringFormat::Hexadecimal)
    }

    fn utf16le_pdf_string(text: &str) -> Object {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        Object::String(bytes, StringFormat::Hexadecimal)
    }

    fn build_sample_pdf() -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_tree_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new("Tj", vec![Object::string_literal("Hello Inkling PDF")]),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(
            Dictionary::new(),
            content.encode().expect("encode"),
        ));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_tree_id,
            "Contents" => content_id,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });
        doc.objects.insert(
            pages_tree_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![page_id.into()],
                "Count" => 1,
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_tree_id,
        });
        let info_id = doc.add_object(dictionary! {
            "Title" => Object::string_literal("Systems Design Notes"),
            "Author" => Object::string_literal("Grace Hopper"),
        });
        doc.trailer.set("Root", catalog_id);
        doc.trailer.set("Info", info_id);
        let mut out = Vec::new();
        doc.save_to(&mut out).expect("save");
        out
    }

    #[test]
    fn extracts_pdf_metadata_page_count_and_text() {
        let pdf = build_sample_pdf();
        let extracted = extract_pdf(&pdf).expect("extract");
        assert_eq!(extracted.metadata.page_count, 1);
        assert_eq!(
            extracted.metadata.title.as_deref(),
            Some("Systems Design Notes")
        );
        assert_eq!(extracted.metadata.author.as_deref(), Some("Grace Hopper"));
        assert!(extracted.text.contains("Hello Inkling PDF"));
    }

    #[test]
    fn decodes_utf16le_and_utf16be_metadata_and_skips_corrupt_page_streams() {
        let mut doc = Document::with_version("1.5");
        let pages_tree_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });

        // Page 1 has a corrupt FlateDecode stream that cannot be decompressed.
        let bad_stream_id = doc.add_object(Stream::new(
            dictionary! { "Filter" => "FlateDecode" },
            b"not-valid-zlib-compressed-stream".to_vec(),
        ));
        let bad_page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_tree_id,
            "Contents" => bad_stream_id,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });

        // Page 2 has valid readable text.
        let good_content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new("Tj", vec![Object::string_literal("Readable Page Two")]),
                Operation::new("ET", vec![]),
            ],
        };
        let good_stream_id = doc.add_object(Stream::new(
            Dictionary::new(),
            good_content.encode().expect("encode"),
        ));
        let good_page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_tree_id,
            "Contents" => good_stream_id,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });

        doc.objects.insert(
            pages_tree_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![bad_page_id.into(), good_page_id.into()],
                "Count" => 2,
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_tree_id,
        });
        let info_id = doc.add_object(dictionary! {
            "Title" => utf16le_pdf_string("UTF-16LE Title — Café"),
            "Author" => utf16be_pdf_string("UTF-16BE Author"),
            "Subject" => utf16le_pdf_string("Resilient Parsing"),
        });
        doc.trailer.set("Root", catalog_id);
        doc.trailer.set("Info", info_id);

        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).expect("save");

        let extracted = extract_pdf(&bytes).expect("extract");
        assert_eq!(extracted.metadata.page_count, 2);
        assert_eq!(
            extracted.metadata.title.as_deref(),
            Some("UTF-16LE Title — Café")
        );
        assert_eq!(
            extracted.metadata.author.as_deref(),
            Some("UTF-16BE Author")
        );
        assert_eq!(
            extracted.metadata.subject.as_deref(),
            Some("Resilient Parsing")
        );
        assert!(extracted.text.contains("Readable Page Two"));
    }

    #[test]
    fn rejects_corrupt_pdf_bytes() {
        assert!(extract_pdf(b"not a pdf").is_err());
    }

    #[test]
    fn strips_nul_control_bytes_and_collapses_excessive_whitespace() {
        let messy =
            "\0\0  Hello\0   \t\t  Inkling\x07\r\n\r\n\r\n\r\n  Second\0   paragraph   \n\n\n";
        assert_eq!(clean_pdf_text(messy), "Hello Inkling\n\nSecond paragraph");
        assert_eq!(clean_pdf_text("\0\0   \t\n\r  \0"), "");
        assert_eq!(
            clean_pdf_text("Line 1\r\0\nLine 2\r\n   \r\nLine 3\x0B\x0C"),
            "Line 1\nLine 2\n\nLine 3"
        );
        assert_eq!(
            clean_pdf_text("Alpha\u{00A0}\u{00A0}Beta\rGamma"),
            "Alpha Beta\nGamma"
        );

        // End-to-end PDF containing NUL bytes and excessive spaces in a text operator.
        let mut doc = Document::with_version("1.5");
        let pages_tree_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new(
                    "Tj",
                    vec![Object::String(
                        b"Clean\0\0    PDF\0   Text".to_vec(),
                        StringFormat::Literal,
                    )],
                ),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(
            Dictionary::new(),
            content.encode().expect("encode"),
        ));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_tree_id,
            "Contents" => content_id,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
        });
        doc.objects.insert(
            pages_tree_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![page_id.into()],
                "Count" => 1,
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_tree_id,
        });
        doc.trailer.set("Root", catalog_id);
        let mut pdf_bytes = Vec::new();
        doc.save_to(&mut pdf_bytes).expect("save");

        let extracted = extract_pdf(&pdf_bytes).expect("extract");
        assert!(!extracted.text.contains('\0'));
        assert_eq!(extracted.text, "Clean PDF Text");
    }

    #[test]
    fn extracts_pdf_from_buffered_reader_with_parity() {
        let pdf = build_sample_pdf();
        let from_slice = extract_pdf(&pdf).expect("extract slice");
        let from_reader =
            extract_pdf_from_reader(std::io::Cursor::new(&pdf)).expect("extract reader");
        assert_eq!(from_reader.metadata, from_slice.metadata);
        assert_eq!(from_reader.text, from_slice.text);
    }

    #[test]
    fn short_circuits_multi_page_extraction_once_text_budget_is_satisfied() {
        let mut doc = Document::with_version("1.5");
        let pages_tree_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let mut kids = Vec::new();
        for label in [
            "First page content",
            "Second page content",
            "Third page content",
        ] {
            let content = Content {
                operations: vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 12.into()]),
                    Operation::new("Td", vec![72.into(), 720.into()]),
                    Operation::new("Tj", vec![Object::string_literal(label)]),
                    Operation::new("ET", vec![]),
                ],
            };
            let content_id = doc.add_object(Stream::new(
                Dictionary::new(),
                content.encode().expect("encode"),
            ));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_tree_id,
                "Contents" => content_id,
                "Resources" => resources_id,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            });
            kids.push(page_id.into());
        }
        doc.objects.insert(
            pages_tree_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => 3,
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_tree_id,
        });
        doc.trailer.set("Root", catalog_id);
        let mut pdf_bytes = Vec::new();
        doc.save_to(&mut pdf_bytes).expect("save");

        let bounded = extract_pdf_with_budget(&pdf_bytes, 24).expect("bounded");
        assert_eq!(bounded.metadata.page_count, 3);
        assert!(bounded.text.len() <= 24);
        assert!(bounded.text.starts_with("First page content"));
        assert!(!bounded.text.contains("Third page"));
    }

    #[test]
    fn decodes_pdf_metadata_strings_without_redundant_intermediate_allocations() {
        let be = utf16be_pdf_string("  Hello\0 \x07World 🦀  ");
        assert_eq!(
            read_pdf_string(Some(&be)).as_deref(),
            Some("Hello World 🦀")
        );

        let le = utf16le_pdf_string("\0\t  Systems Guide  \n");
        assert_eq!(read_pdf_string(Some(&le)).as_deref(), Some("Systems Guide"));

        let clean_utf8 = Object::string_literal("  Clean Title  ");
        assert_eq!(
            read_pdf_string(Some(&clean_utf8)).as_deref(),
            Some("Clean Title")
        );

        let dirty_utf8 = Object::String(b"\0  Dirty\x07Title\0  ".to_vec(), StringFormat::Literal);
        assert_eq!(
            read_pdf_string(Some(&dirty_utf8)).as_deref(),
            Some("DirtyTitle")
        );

        let blank = Object::String(b"\0 \t \x07 ".to_vec(), StringFormat::Literal);
        assert_eq!(read_pdf_string(Some(&blank)), None);
    }

    #[test]
    fn enforces_pdf_byte_size_page_count_and_metadata_caps() {
        let sample = build_sample_pdf();
        assert!(matches!(
            extract_pdf_with_limits(&sample, 16, MAX_PDF_PAGES, MAX_PDF_CHARS),
            Err(PdfError::TooLarge { limit: 16 })
        ));
        assert!(matches!(
            extract_pdf_with_limits(&sample, MAX_PDF_BYTES, 0, MAX_PDF_CHARS),
            Err(PdfError::TooManyPages { count: 1, limit: 0 })
        ));

        let giant_meta = Object::String(
            vec![b'A'; MAX_PDF_METADATA_BYTES * 2],
            StringFormat::Literal,
        );
        let decoded = read_pdf_string(Some(&giant_meta)).expect("capped metadata");
        assert_eq!(decoded.len(), MAX_PDF_METADATA_BYTES);
    }
}
