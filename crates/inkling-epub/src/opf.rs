use crate::EpubMetadata;
use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};
use std::collections::HashMap;

pub(crate) fn parse_rootfile_path(container_xml: &str) -> Option<String> {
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
pub(crate) struct ManifestItem {
    pub(crate) href: String,
    pub(crate) media_type: String,
}

#[derive(Debug, Default)]
pub(crate) struct ParsedOpf {
    pub(crate) metadata: EpubMetadata,
    pub(crate) manifest: std::collections::HashMap<String, ManifestItem>,
    pub(crate) spine: Vec<String>,
    cover_meta_id: Option<String>,
    cover_property_id: Option<String>,
    first_image_id: Option<String>,
}

impl ParsedOpf {
    pub(crate) fn cover_item(&self) -> Option<&ManifestItem> {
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
pub(crate) fn count_opf_entries(opf_xml: &str) -> (usize, usize) {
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

pub(crate) fn parse_opf(opf_xml: &str) -> ParsedOpf {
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
pub(crate) fn append_stripped_xml_text(xml: &str, out: &mut String, max_bytes: usize) -> bool {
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
