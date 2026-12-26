//! What an ebook's package file says of the book, as `packages/jobs/src/epub.ts` reads it. The
//! file is anyone's, so nothing in it is trusted to be whole or as large as it says.

use crate::text::{decode_entities, words};
use flate2::read::DeflateDecoder;
use percent_encoding::percent_decode_str;
use quick_xml::events::Event;
use quick_xml::Reader;
use regex::Regex;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::LazyLock;

const MEGABYTE: usize = 1024 * 1024;
const MAX_XML_BYTES: usize = 4 * MEGABYTE;
const MAX_COVER_BYTES: usize = 25 * MEGABYTE;
/// Reading stops here when counting pages; a longer book is drawn at the thickest anyway.
const MAX_TEXT_BYTES: usize = 48 * MEGABYTE;
/// About 300 words of 6 characters: a printed trade paperback's page.
const CHARACTERS_PER_PAGE: f64 = 1_800.0;

pub struct Book {
    /// Its title, author, description, ISBN and estimated pages.
    pub about: Value,
    pub cover: Option<Vec<u8>>,
}

struct Entry {
    method: u16,
    compressed: usize,
    size: usize,
    offset: usize,
}

struct Zip<'a> {
    bytes: &'a [u8],
    entries: HashMap<String, Entry>,
}

const DAMAGED: &str = "damaged zip directory";
const DAMAGED_ENTRY: &str = "damaged zip entry";

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u16::from_le_bytes(*bytes))
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u32::from_le_bytes(*bytes) as usize)
}

impl<'a> Zip<'a> {
    /// Reads the central directory. Zip64 archives are refused.
    fn open(bytes: &'a [u8]) -> Result<Self, String> {
        // The record is 22 bytes, then a comment of at most 65,535.
        let tail = bytes.len().saturating_sub(65_557);
        let end = bytes[tail..]
            .windows(22)
            .rposition(|record| record.starts_with(b"PK\x05\x06"))
            .ok_or("not a zip archive")?
            + tail;
        let entries = Self::directory(bytes, end).ok_or(DAMAGED)?;
        Ok(Self { bytes, entries })
    }

    fn directory(bytes: &[u8], end: usize) -> Option<HashMap<String, Entry>> {
        let mut entries = HashMap::new();
        let mut at = long(bytes, end + 16)?;
        for _ in 0..short(bytes, end + 10)? {
            if !bytes.get(at..)?.starts_with(b"PK\x01\x02") {
                return None;
            }
            let name_end = at + 46 + usize::from(short(bytes, at + 28)?);
            let name = String::from_utf8_lossy(bytes.get(at + 46..name_end)?);
            let entry = Entry {
                method: short(bytes, at + 10)?,
                compressed: long(bytes, at + 20)?,
                size: long(bytes, at + 24)?,
                offset: long(bytes, at + 42)?,
            };
            entries.insert(name.into_owned(), entry);
            at = name_end
                + usize::from(short(bytes, at + 30)?)
                + usize::from(short(bytes, at + 32)?);
        }
        Some(entries)
    }

    fn read(&self, entry: &Entry, most: usize) -> Result<Cow<'a, [u8]>, String> {
        // The declared size is only a hint; the caps on the bytes themselves are what hold.
        if entry.size > most {
            return Err("zip entry is too large".into());
        }
        let data = self.data(entry).ok_or(DAMAGED_ENTRY)?;
        match entry.method {
            0 if data.len() > most => Err("zip entry is too large".into()),
            0 => Ok(data.into()),
            8 => {
                let mut whole = Vec::new();
                DeflateDecoder::new(data)
                    .take(most as u64 + 1)
                    .read_to_end(&mut whole)
                    .map_err(|_| DAMAGED_ENTRY)?;
                if whole.len() > most {
                    return Err("zip entry is too large".into());
                }
                Ok(whole.into())
            }
            method => Err(format!("unsupported zip compression {method}")),
        }
    }

    fn data(&self, entry: &Entry) -> Option<&'a [u8]> {
        let header = self.bytes.get(entry.offset..)?;
        if !header.starts_with(b"PK\x03\x04") {
            return None;
        }
        let start = 30 + usize::from(short(header, 26)?) + usize::from(short(header, 28)?);
        let data = header.get(start..)?;
        Some(&data[..entry.compressed.min(data.len())])
    }

    fn text(&self, entry: &Entry) -> Result<String, String> {
        let bytes = self.read(entry, MAX_XML_BYTES)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn elements(&self, name: &str) -> Result<Option<Vec<Element>>, String> {
        let entry = self.entries.get(name);
        entry
            .map(|entry| Ok(elements(&self.text(entry)?)))
            .transpose()
    }
}

/// An element by its name without a prefix, in lowercase.
struct Element {
    name: String,
    attributes: Vec<(String, String)>,
    /// Kept only for the elements this file reads the text of.
    text: String,
}

impl Element {
    fn get(&self, name: &str) -> Option<&str> {
        let mut attributes = self.attributes.iter();
        let (_, value) = attributes.find(|(key, _)| key == name)?;
        Some(value)
    }

    fn is_image(&self) -> bool {
        let kind = self.get("media-type");
        kind.is_some_and(|kind| kind.starts_with("image/"))
    }
}

/// Every element of an XML file or a page, in order. Books break the rules of both often, so tags
/// need not match, and a mistake the reader cannot pass ends the list there.
fn elements(source: &str) -> Vec<Element> {
    let mut reader = Reader::from_str(source);
    let config = reader.config_mut();
    config.check_end_names = false;
    config.allow_unmatched_ends = true;
    config.allow_dangling_amp = true;
    let mut found: Vec<Element> = Vec::new();
    // The element whose text is being read, and how many of its name are open.
    let mut open: Option<(usize, usize)> = None;
    while let Ok(event) = reader.read_event() {
        let is_start = matches!(event, Event::Start(_));
        let text = match event {
            Event::Eof => break,
            Event::Start(tag) | Event::Empty(tag) => {
                let name = tag.local_name().as_ref().to_ascii_lowercase();
                let mut attributes = tag.html_attributes();
                let attributes = attributes.with_checks(false).flatten().map(|attribute| {
                    let value = decode_entities(&attribute.value).into_owned();
                    (attribute.key.as_ref().to_string(), value)
                });
                match &mut open {
                    Some((of, depth)) if is_start && found[*of].name == name => *depth += 1,
                    None if is_start && has_text(&name) => open = Some((found.len(), 1)),
                    _ => {}
                }
                found.push(Element {
                    attributes: attributes.collect(),
                    name,
                    text: String::new(),
                });
                continue;
            }
            Event::End(tag) => {
                if let Some((of, depth)) = &mut open {
                    let name = tag.local_name();
                    if name.as_ref().eq_ignore_ascii_case(&found[*of].name) {
                        *depth -= 1;
                        if *depth == 0 {
                            open = None;
                        }
                    }
                }
                continue;
            }
            Event::Text(text) => text.xml10_content().into_owned(),
            Event::CData(text) => text.xml10_content().into_owned(),
            Event::GeneralRef(name) => {
                let entity = format!("&{};", name.xml10_content());
                decode_entities(&entity).into_owned()
            }
            _ => continue,
        };
        if let Some((of, _)) = open {
            found[of].text.push_str(&text);
        }
    }
    found
}

fn has_text(name: &str) -> bool {
    matches!(name, "title" | "creator" | "identifier" | "description")
}

fn one_line(text: &str) -> String {
    words(text).collect::<Vec<_>>().join(" ")
}

static TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->|</?[A-Za-z][^>]*>").expect("a valid pattern"));

/// The text of markup, as a page would show it.
fn plain_text(markup: &str) -> String {
    one_line(&decode_entities(&TAG.replace_all(markup, "")))
}

static UNSEEN: LazyLock<Regex> = LazyLock::new(|| {
    let part = |name: &str| format!(r"<{name}\b.*?</{name}\s*>");
    let parts = ["head", "style", "script"].map(part).join("|");
    Regex::new(&format!("(?is){parts}")).expect("a valid pattern")
});
static ANY_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new("<[^>]*>").expect("a valid pattern"));
static REFERENCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("&[#0-9A-Za-z_]+;").expect("a valid pattern"));

/// How many characters of a chapter a reader sees, as JavaScript counts them.
fn length_of_text(markup: &str) -> usize {
    let seen = UNSEEN.replace_all(markup, " ");
    let seen = ANY_TAG.replace_all(&seen, " ");
    let seen = REFERENCE.replace_all(&seen, "x");
    let lengths = words(&seen).map(|word| word.encode_utf16().count() + 1);
    lengths.sum::<usize>().saturating_sub(1)
}

/// A link resolved against the file that has it, as a zip entry's name.
fn entry_name(base: &str, href: &str) -> String {
    let path = href.split('#').next().unwrap_or_default();
    // One that cannot be decoded is looked up as written.
    let path = percent_decode_str(path)
        .decode_utf8()
        .unwrap_or(path.into());
    let folder = base.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut parts = Vec::new();
    for part in folder.split('/').chain(path.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

static ISBN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:URN:)?ISBN(?:-1[03])?:?").expect("a valid pattern"));

/// `normalizeIsbn` in `packages/ingestion/src/book.ts`: a verified ISBN-13.
pub fn isbn(value: &str) -> Option<String> {
    let value = value.to_uppercase();
    let cleaned: String = words(&ISBN.replace(&value, "")).collect();
    let cleaned = cleaned.replace('-', "");
    let digit = |at: char| at.to_digit(10);
    let with_check = |first: &str| {
        let sum: u32 = first
            .chars()
            .filter_map(digit)
            .enumerate()
            .map(|(at, digit)| if at % 2 == 0 { digit } else { digit * 3 })
            .sum();
        format!("{first}{}", (10 - sum % 10) % 10)
    };
    let (body, last) = cleaned.char_indices().next_back()?;
    let first = &cleaned[..body];
    if !first.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    match first.len() {
        9 => {
            let check = if last == 'X' { 10 } else { digit(last)? };
            let digits = first.chars().filter_map(digit).zip((2..=10).rev());
            let sum: u32 = digits.map(|(digit, weight)| digit * weight).sum();
            (sum + check)
                .is_multiple_of(11)
                .then(|| with_check(&format!("978{first}")))
        }
        12 if first.starts_with("978") || first.starts_with("979") => {
            Some(with_check(first)).filter(|whole| *whole == cleaned)
        }
        _ => None,
    }
}

pub fn read(bytes: &[u8]) -> Result<Book, String> {
    const NO_PACKAGE: &str = "the EPUB has no package file";
    let zip = Zip::open(bytes)?;
    let container = zip.elements("META-INF/container.xml")?.ok_or(NO_PACKAGE)?;
    let root = container.iter().find(|element| element.name == "rootfile");
    let package = root
        .and_then(|root| root.get("full-path"))
        .ok_or(NO_PACKAGE)?;
    let opf = zip.elements(package)?.ok_or(NO_PACKAGE)?;
    let all = |name: &'static str| opf.iter().filter(move |element| element.name == name);
    let text = |name| all(name).next().map_or("", |element| &element.text);

    let mut authors = HashSet::new();
    let author: Vec<_> = all("creator")
        .map(|creator| one_line(&creator.text))
        .filter(|author| !author.is_empty() && authors.insert(author.clone()))
        .collect();
    let about = json!({
        "title": one_line(text("title")),
        "author": author.join(", "),
        "description": plain_text(text("description")),
        "isbn": all("identifier").find_map(|identifier| isbn(&identifier.text)),
        "pages": pages(&zip, package, &opf)?,
    });
    let cover = cover_name(&zip, package, &opf)?;
    let cover = cover.and_then(|name| zip.entries.get(&name));
    let cover = cover.map(|entry| zip.read(entry, MAX_COVER_BYTES));
    Ok(Book {
        about,
        cover: cover.transpose()?.map(Cow::into_owned),
    })
}

fn cover_name(zip: &Zip, package: &str, opf: &[Element]) -> Result<Option<String>, String> {
    let all = |name: &'static str| opf.iter().filter(move |element| element.name == name);
    let named = all("meta")
        .find(|meta| meta.get("name") == Some("cover"))
        .and_then(|meta| meta.get("content"))
        .filter(|id| !id.is_empty());
    let is_marked = |item: &&Element| {
        words(item.get("properties").unwrap_or_default()).any(|word| word == "cover-image")
    };
    let sounds_like_one = |item: &&Element| {
        let says_cover = |name| {
            let value = item.get(name).unwrap_or_default();
            value.to_ascii_lowercase().contains("cover")
        };
        item.is_image() && (says_cover("id") || says_cover("href"))
    };
    let item = all("item")
        .find(is_marked)
        .or_else(|| {
            all("item").find(|item| named.is_some() && item.get("id") == named && item.is_image())
        })
        .or_else(|| all("item").find(sounds_like_one));
    if let Some(item) = item {
        let href = item.get("href").unwrap_or_default();
        return Ok(Some(entry_name(package, href)));
    }
    // EPUB 2 books may only point at a cover page; its first picture is the cover.
    let page = all("reference").find(|reference| reference.get("type") == Some("cover"));
    let Some(page) = page else {
        return Ok(None);
    };
    let page = entry_name(package, page.get("href").unwrap_or_default());
    let shown = zip.elements(&page)?.unwrap_or_default();
    let first = |name| shown.iter().find(|element| element.name == name);
    let source = first("img").and_then(|img| img.get("src")).or_else(|| {
        let image = first("image")?;
        image.get("xlink:href").or_else(|| image.get("href"))
    });
    Ok(source
        .filter(|source| !source.is_empty())
        .map(|source| entry_name(&page, source)))
}

/// Estimated from the length of the reading order's text.
fn pages(zip: &Zip, package: &str, opf: &[Element]) -> Result<Option<u64>, String> {
    let items = opf.iter().filter(|element| element.name == "item");
    let hrefs: HashMap<_, _> = items
        .filter_map(|item| Some((item.get("id")?, item.get("href")?)))
        .collect();
    let (mut characters, mut read) = (0, 0);
    for reference in opf.iter().filter(|element| element.name == "itemref") {
        let href = reference.get("idref").and_then(|id| hrefs.get(id));
        let entry = href.and_then(|href| zip.entries.get(&entry_name(package, href)));
        let Some(entry) = entry else {
            continue;
        };
        if entry.size > MAX_XML_BYTES || read + entry.size > MAX_TEXT_BYTES {
            continue;
        }
        let text = zip.text(entry)?;
        // A size that lies cannot make this read more than it may.
        read += entry.size.max(text.len());
        characters += length_of_text(&text);
    }
    let pages = (characters as f64 / CHARACTERS_PER_PAGE).round().max(1.0);
    Ok((characters > 0).then_some(pages as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::DeflateEncoder;
    use flate2::Compression;
    use std::io::Write;

    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut body, mut directory) = (Vec::new(), Vec::new());
        for (name, bytes) in files {
            let mut data = DeflateEncoder::new(Vec::new(), Compression::fast());
            data.write_all(bytes).unwrap();
            let data = data.finish().unwrap();
            // The size it says is a lie.
            let sizes = [0, data.len() as u32, 10].map(u32::to_le_bytes).concat();
            let names = [name.len() as u16, 0].map(u16::to_le_bytes).concat();
            let offset = (body.len() as u32).to_le_bytes();
            let head = [20u16, 0, 8, 0, 0].map(u16::to_le_bytes).concat();
            let name = name.as_bytes();
            directory.extend([b"PK\x01\x02\x14\0", &head[..], &sizes, &names].concat());
            directory.extend([&[0; 10][..], &offset, name].concat());
            body.extend([b"PK\x03\x04", &head[..], &sizes, &names, name, &data].concat());
        }
        let count = (files.len() as u16).to_le_bytes();
        let places = [directory.len(), body.len()].map(|at| (at as u32).to_le_bytes());
        let end = [
            b"PK\x05\x06\0\0\0\0",
            &count[..],
            &count,
            &places.concat(),
            &[0; 2],
        ]
        .concat();
        [body, directory, end].concat()
    }

    const CONTAINER: (&str, &[u8]) = (
        "META-INF/container.xml",
        br#"<container><rootfiles><rootfile full-path="a/b.opf"/></rootfiles></container>"#,
    );

    #[test]
    fn a_careless_book_is_read() {
        let opf =
            br#"<package xmlns:dc="x"><metadata><dc:title>Salt &amp; <b>Sea</b>&nbsp;I</dc:title>
            <dc:creator>One</dc:creator><dc:creator/><dc:creator>One</dc:creator></dc:wrong>
            <dc:description><![CDATA[<p>5 < 6 &amp; more</p>]]></dc:description>
            <dc:identifier>no</dc:identifier><dc:identifier>ISBN-10: 0-8044-2957-X</dc:identifier>
            </metadata><manifest><item id=cover href='../pics/%43over.png' media-type="image/png"/>"#;
        let files = [CONTAINER, ("a/b.opf", opf), ("pics/Cover.png", b"picture")];
        let book = read(&zip(&files)).unwrap();
        assert_eq!(
            book.about,
            json!({
                "title": "Salt & Sea I",
                "author": "One",
                "description": "5 < 6 & more",
                "isbn": "9780804429573",
                "pages": null,
            })
        );
        assert_eq!(book.cover.unwrap(), b"picture");
    }

    #[test]
    fn a_picture_that_inflates_past_the_cap_is_refused() {
        let opf = br#"<item id="c" href="c.png" media-type="image/png" properties="cover-image"/>"#;
        let bomb = vec![0; MAX_COVER_BYTES + 1];
        let book = zip(&[CONTAINER, ("a/b.opf", opf), ("a/c.png", &bomb)]);
        assert_eq!(read(&book).err().unwrap(), "zip entry is too large");
    }

    #[test]
    fn an_entry_kept_as_it_is_past_the_cap_is_refused() {
        let bytes = [&b"PK\x03\x04"[..], &[0; 26], b"12345"].concat();
        let entry = Entry {
            method: 0,
            compressed: 5,
            size: 1,
            offset: 0,
        };
        let zip = Zip {
            bytes: &bytes,
            entries: HashMap::new(),
        };
        assert_eq!(zip.read(&entry, 5).unwrap(), &b"12345"[..]);
        assert_eq!(zip.read(&entry, 4).unwrap_err(), "zip entry is too large");
    }

    #[test]
    fn a_damaged_file_is_refused() {
        let whole = zip(&[CONTAINER, ("a/b.opf", b"<title>Bare</title>")]);
        assert_eq!(read(&whole).unwrap().about["title"], "Bare");
        for length in 0..whole.len() {
            assert!(read(&whole[..length]).is_err());
        }
        // No single wrong byte may take the reader outside the file.
        for at in 0..whole.len() {
            let mut wrong = whole.clone();
            wrong[at] = 0xff;
            let _ = read(&wrong);
        }
    }
}
