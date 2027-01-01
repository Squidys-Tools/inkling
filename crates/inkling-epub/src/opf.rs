use crate::EpubMetadata;
use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};
use std::collections::HashMap;

pub(super) fn parse_rootfile_path(container_xml: &str) -> Option<String> {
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
pub(super) struct ManifestItem {
    pub(super) href: String,
    pub(super) media_type: String,
}

#[derive(Debug, Default)]
pub(super) struct ParsedOpf {
    pub(super) metadata: EpubMetadata,
    pub(super) manifest: HashMap<String, ManifestItem>,
    pub(super) spine: Vec<String>,
    cover_meta_id: Option<String>,
    cover_property_id: Option<String>,
    first_image_id: Option<String>,
}

impl ParsedOpf {
    pub(super) fn cover_item(&self) -> Option<&ManifestItem> {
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
pub(super) fn count_opf_entries(opf_xml: &str) -> (usize, usize) {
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

pub(super) fn parse_opf(opf_xml: &str) -> ParsedOpf {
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
    reader.config_mut().check_end_names = false;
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

fn unescape_xml_entities(raw: &str) -> std::borrow::Cow<'_, str> {
    if !raw.as_bytes().contains(&b'&') {
        return std::borrow::Cow::Borrowed(raw);
    }
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0_usize;
    while i < bytes.len() {
        if bytes[i] == b'&'
            && let Some(rel_semi) = bytes[i + 1..].iter().position(|&b| b == b';')
            && rel_semi <= 10
        {
            let entity = &raw[i + 1..i + 1 + rel_semi];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                i += rel_semi + 2;
                continue;
            }
        }
        let next_amp = bytes[i + 1..]
            .iter()
            .position(|&b| b == b'&')
            .map_or(bytes.len(), |pos| i + 1 + pos);
        out.push_str(&raw[i..next_amp]);
        i = next_amp;
    }
    std::borrow::Cow::Owned(out)
}

#[inline]
fn append_text_chunk(
    chunk: &str,
    out: &mut String,
    max_bytes: usize,
    chapter_has_text: &mut bool,
) -> bool {
    let trimmed = chunk.trim();
    if trimmed.is_empty() {
        return true;
    }
    let sep = if *chapter_has_text {
        " "
    } else if out.is_empty() {
        ""
    } else {
        "\n\n"
    };
    let Some(remaining) = max_bytes.checked_sub(out.len() + sep.len()) else {
        return false;
    };
    if remaining == 0 {
        return false;
    }
    if trimmed.len() <= remaining {
        out.push_str(sep);
        out.push_str(trimmed);
        *chapter_has_text = true;
        true
    } else {
        let mut end = remaining;
        while end > 0 && !trimmed.is_char_boundary(end) {
            end -= 1;
        }
        if end > 0 {
            out.push_str(sep);
            out.push_str(&trimmed[..end]);
            *chapter_has_text = true;
        }
        false
    }
}

#[inline]
fn is_skip_tag_name(raw_tag: &[u8]) -> bool {
    let local = raw_tag
        .iter()
        .rposition(|&b| b == b':')
        .map_or(raw_tag, |idx| &raw_tag[idx + 1..]);
    local.eq_ignore_ascii_case(b"script") || local.eq_ignore_ascii_case(b"style")
}

/// Strips XHTML/XML tags and streams visible text directly into `out` up to
/// `max_bytes`, returning `true` when at least one non-empty token was emitted.
pub(super) fn append_stripped_xml_text(xml: &str, out: &mut String, max_bytes: usize) -> bool {
    let bytes = xml.as_bytes();
    let len = bytes.len();
    let mut i = 0_usize;
    let mut in_skip = false;
    let mut chapter_has_text = false;

    while i < len {
        // Scan text up to next `<`.
        let text_start = i;
        while i < len && bytes[i] != b'<' {
            i += 1;
        }
        if !in_skip && i > text_start {
            let decoded = unescape_xml_entities(&xml[text_start..i]);
            if !append_text_chunk(&decoded, out, max_bytes, &mut chapter_has_text) {
                break;
            }
        }
        if i >= len {
            break;
        }

        // Handle comments `<!-- ... -->` and CDATA `<![CDATA[ ... ]]>`.
        if bytes[i..].starts_with(b"<!--") {
            i += 4;
            while i + 2 < len && !(bytes[i] == b'-' && bytes[i + 1] == b'-' && bytes[i + 2] == b'>')
            {
                i += 1;
            }
            i = (i + 3).min(len);
            continue;
        }
        if bytes[i..].starts_with(b"<![CDATA[") {
            let cdata_start = i + 9;
            let mut j = cdata_start;
            while j + 2 < len && !(bytes[j] == b']' && bytes[j + 1] == b']' && bytes[j + 2] == b'>')
            {
                j += 1;
            }
            if !in_skip
                && j > cdata_start
                && !append_text_chunk(&xml[cdata_start..j], out, max_bytes, &mut chapter_has_text)
            {
                break;
            }
            i = (j + 3).min(len);
            continue;
        }

        // Parse tag `<...>` (handling quoted attributes that might contain `>`).
        let tag_open = i;
        i += 1;
        let is_end = i < len && bytes[i] == b'/';
        if is_end {
            i += 1;
        }
        let name_start = i;
        while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/' {
            i += 1;
        }
        let tag_name = &bytes[name_start..i];

        let mut quote: u8 = 0;
        while i < len {
            let b = bytes[i];
            if quote != 0 {
                if b == quote {
                    quote = 0;
                }
            } else if b == b'"' || b == b'\'' {
                quote = b;
            } else if b == b'>' {
                break;
            }
            i += 1;
        }
        let self_closing = i > tag_open + 1 && bytes[i.saturating_sub(1)] == b'/';
        if i < len {
            i += 1;
        }

        if is_end {
            if in_skip && is_skip_tag_name(tag_name) {
                in_skip = false;
            }
        } else if !self_closing && is_skip_tag_name(tag_name) {
            in_skip = true;
        }
    }
    chapter_has_text
}
