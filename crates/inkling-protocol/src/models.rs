use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Canonical item kinds supported by inkling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemKind {
    Article,
    Image,
    Note,
    #[serde(rename = "PDF")]
    Pdf,
    Quote,
    Video,
    Post,
    Book,
    File,
}

impl ItemKind {
    pub const ALL: [Self; 9] = [
        Self::Article,
        Self::Image,
        Self::Note,
        Self::Pdf,
        Self::Quote,
        Self::Video,
        Self::Post,
        Self::Book,
        Self::File,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Article => "Article",
            Self::Image => "Image",
            Self::Note => "Note",
            Self::Pdf => "PDF",
            Self::Quote => "Quote",
            Self::Video => "Video",
            Self::Post => "Post",
            Self::Book => "Book",
            Self::File => "File",
        }
    }

    #[inline]
    pub fn parse(raw: &str) -> Option<Self> {
        let raw_bytes = raw.as_bytes();
        let bytes = match (raw_bytes.first(), raw_bytes.last()) {
            (Some(&first), Some(&last))
                if first.is_ascii_alphabetic() && last.is_ascii_alphabetic() =>
            {
                raw_bytes
            }
            _ => raw.trim().as_bytes(),
        };
        match bytes.len() {
            3 if bytes.eq_ignore_ascii_case(b"pdf") => Some(Self::Pdf),
            4 => match bytes[0] | 0x20 {
                b'n' if bytes.eq_ignore_ascii_case(b"note") => Some(Self::Note),
                b'p' if bytes.eq_ignore_ascii_case(b"post") => Some(Self::Post),
                b'b' if bytes.eq_ignore_ascii_case(b"book") => Some(Self::Book),
                b'f' if bytes.eq_ignore_ascii_case(b"file") => Some(Self::File),
                _ => None,
            },
            5 => match bytes[0] | 0x20 {
                b'i' if bytes.eq_ignore_ascii_case(b"image") => Some(Self::Image),
                b'q' if bytes.eq_ignore_ascii_case(b"quote") => Some(Self::Quote),
                b'v' if bytes.eq_ignore_ascii_case(b"video") => Some(Self::Video),
                _ => None,
            },
            7 if bytes.eq_ignore_ascii_case(b"article") => Some(Self::Article),
            _ => None,
        }
    }

    /// Parses an `ItemKind` case-insensitively, falling back to `ItemKind::File`
    /// when `raw` is empty or unrecognized.
    pub fn parse_or_default(raw: &str) -> Self {
        Self::parse(raw).unwrap_or(Self::File)
    }
}

/// Subset of item metadata sent over IPC for card rendering.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub social: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_urls: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_dimensions: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead_image_path: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_width: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_height: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_aspect_ratio: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf_page_count: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_seconds: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_size_bytes: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading_minutes: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub book: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample: Option<bool>,
}

/// Summary card record sent over IPC for grid virtualization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryCard {
    pub id: String,
    pub kind: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub source_url: Option<String>,
    pub source_label: Option<String>,
    pub local_asset_path: Option<String>,
    pub thumbnail_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub palette: Option<Vec<String>>,
    pub ocr_text: String,
    pub created_at: i64,
    pub archived: bool,
    pub metadata: CardMetadata,
    pub has_article_content: bool,
    pub updated_at: i64,
}

impl LibraryCard {
    /// The words shown beside an item: what was read from a PDF or picture, else its
    /// description. A picture's own caption wins, and text read from it shows only
    /// when most of it looks like words.
    #[must_use]
    pub fn info_text(&self) -> &str {
        let caption = self.description.as_deref().map_or("", str::trim);
        let read = self.ocr_text.trim();
        match ItemKind::parse_or_default(&self.kind) {
            ItemKind::Image if !caption.is_empty() => caption,
            ItemKind::Image if looks_like_words(read) => read,
            ItemKind::Image => "",
            ItemKind::Pdf if !read.is_empty() => read,
            _ => caption,
        }
    }
}

fn looks_like_words(text: &str) -> bool {
    let is_word = |token: &&str| {
        if token.chars().all(|c| c.is_ascii_alphabetic()) {
            token.len() >= 3 && token.contains(|c: char| "aeiouy".contains(c.to_ascii_lowercase()))
        } else {
            token.chars().all(char::is_alphabetic) && token.chars().count() >= 2
        }
    };
    let tokens: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    let words = tokens.iter().copied().filter(is_word).count();
    !tokens.is_empty() && words * 100 >= tokens.len() * 45
}

/// Full item record returned when viewing an individual item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDetail {
    pub id: String,
    pub kind: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub source_url: Option<String>,
    pub source_label: Option<String>,
    pub local_asset_path: Option<String>,
    pub thumbnail_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub palette: Option<Vec<String>>,
    pub ocr_text: String,
    pub created_at: i64,
    pub archived: bool,
    pub body: String,
    pub body_format: String,
    pub note: String,
    pub metadata: Map<String, Value>,
    pub updated_at: i64,
}

impl ItemDetail {
    /// The item's words: its body, else what was read from its own file.
    #[must_use]
    pub fn readable_text(&self) -> &str {
        if self.body.is_empty() {
            &self.ocr_text
        } else {
            &self.body
        }
    }
}

/// Item detail with article availability indicator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemRecord {
    #[serde(flatten)]
    pub detail: ItemDetail,
    pub has_article_content: bool,
}

/// Item returned from capture/create operations with deduplication status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapturedItem {
    #[serde(flatten)]
    pub detail: ItemDetail,
    pub existing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemContent {
    pub id: String,
    pub body: String,
    pub body_format: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardPage {
    pub cards: Vec<LibraryCard>,
    pub next: Option<String>,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag")]
pub enum CardScope {
    Active {},
    Archived {},
    Space {
        #[serde(rename = "spaceId")]
        space_id: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpaceKind {
    Smart,
    Regular,
}

impl SpaceKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Smart => "smart",
            Self::Regular => "regular",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("smart") {
            Some(Self::Smart)
        } else if trimmed.eq_ignore_ascii_case("regular") {
            Some(Self::Regular)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpaceColor {
    Blue,
    Orange,
    Green,
    Pink,
    Purple,
    Yellow,
}

impl SpaceColor {
    pub const ALL: [Self; 6] = [
        Self::Blue,
        Self::Orange,
        Self::Green,
        Self::Pink,
        Self::Purple,
        Self::Yellow,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Orange => "orange",
            Self::Green => "green",
            Self::Pink => "pink",
            Self::Purple => "purple",
            Self::Yellow => "yellow",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("blue") {
            Some(Self::Blue)
        } else if trimmed.eq_ignore_ascii_case("orange") {
            Some(Self::Orange)
        } else if trimmed.eq_ignore_ascii_case("green") {
            Some(Self::Green)
        } else if trimmed.eq_ignore_ascii_case("pink") {
            Some(Self::Pink)
        } else if trimmed.eq_ignore_ascii_case("purple") {
            Some(Self::Purple)
        } else if trimmed.eq_ignore_ascii_case("yellow") {
            Some(Self::Yellow)
        } else {
            None
        }
    }

    /// Parses a `SpaceColor` case-insensitively, falling back to `SpaceColor::Blue`
    /// when `raw` is empty or unrecognized.
    pub fn parse_or_default(raw: &str) -> Self {
        Self::parse(raw).unwrap_or(Self::Blue)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Space {
    pub id: String,
    pub name: String,
    pub color: SpaceColor,
    pub query: SpaceQuery,
    pub kind: SpaceKind,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_count: Option<u64>,
}

/// The kinds of background job, as stored in the queue.
pub mod job_kind {
    pub const EXTRACT_URL: &str = "extract-url";
    pub const PROCESS_IMAGE: &str = "process-image";
    pub const EXTRACT_PDF: &str = "extract-pdf";
    pub const EXTRACT_EPUB: &str = "extract-epub";
    pub const OCR_IMAGE: &str = "ocr-image";
    pub const OCR_PDF: &str = "ocr-pdf";
    pub const ARTICLE_IMAGES: &str = "article-images";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum JobStatus {
    Pending,
    Processing,
    Completed,
    Failed,
}

impl JobStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Processing => "processing",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("pending") {
            Some(Self::Pending)
        } else if trimmed.eq_ignore_ascii_case("processing") {
            Some(Self::Processing)
        } else if trimmed.eq_ignore_ascii_case("completed") {
            Some(Self::Completed)
        } else if trimmed.eq_ignore_ascii_case("failed") {
            Some(Self::Failed)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub item_id: String,
    pub kind: String,
    pub status: JobStatus,
    pub retry_count: u32,
    pub max_retries: u32,
    pub error_message: Option<String>,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub completed_at: Option<i64>,
    pub progress_current: u64,
    pub progress_total: Option<u64>,
    pub progress_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryStatus {
    pub database_path: String,
    pub fts5_enabled: bool,
    pub schema_version: u32,
    pub search_indexing: bool,
    pub item_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KindCount {
    pub kind: ItemKind,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportReport {
    pub directory: String,
    pub items: u64,
    pub archived_items: u64,
    pub spaces: u64,
    pub asset_files: u64,
    pub skipped_assets: u64,
    pub database_bytes: u64,
    pub assets_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub imported_items: u64,
    pub skipped_duplicate_items: u64,
    pub imported_spaces: u64,
    pub skipped_duplicate_spaces: u64,
    pub asset_files: u64,
    pub unverified_asset_files: u64,
}

/// What came with a link brought in from another app. It is kept in the item's
/// `imported` metadata, apart from the person's own title and note.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportedFrom {
    pub from: String,
    pub batch: String,
    pub at: i64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub folder: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The Pile the import itself put the item in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space: Option<String>,
    /// Set once the person has made the item their own, so that Undo leaves it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub edited: bool,
    /// The person's edits set `edited`. The old desktop app did not write it: there, any
    /// change after `at` was theirs.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tracked: bool,
}

impl ImportedFrom {
    /// The `metadata` key this is kept under.
    pub const KEY: &str = "imported";
    const MOST_LABELS: usize = 30;
    const LABEL_CHARS: usize = 100;
    const NOTE_CHARS: usize = 10_000;

    /// Bounds what another app's export can put on one item.
    #[must_use]
    pub fn new(
        from: &str,
        batch: &str,
        at: i64,
        tags: &[String],
        folder: &[String],
        note: Option<&str>,
    ) -> Self {
        let cut = |text: &str, most: usize| -> Option<String> {
            let text: String = text.trim().chars().take(most).collect();
            (!text.is_empty()).then_some(text)
        };
        let labels = |values: &[String]| {
            values
                .iter()
                .filter_map(|value| cut(value, Self::LABEL_CHARS))
                .take(Self::MOST_LABELS)
                .collect()
        };
        Self {
            from: cut(from, 60).unwrap_or_else(|| "another app".to_owned()),
            batch: batch.to_owned(),
            at,
            tags: labels(tags),
            folder: labels(folder),
            note: note.and_then(|note| cut(note, Self::NOTE_CHARS)),
            space: None,
            edited: false,
            tracked: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkImportReport {
    pub batch: Option<String>,
    pub added: u64,
    pub existing: u64,
    pub rejected: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkImportUndo {
    pub removed: Vec<String>,
    pub kept: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastLinkImport {
    pub batch: String,
    pub from: String,
    pub imported_at: i64,
    pub count: u64,
    pub kept: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastExport {
    pub exported_at: i64,
    pub items: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebAccess {
    pub enabled: bool,
    pub url: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentAccess {
    pub read: bool,
    pub save: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "_tag")]
pub enum LibraryChange {
    ItemsChanged {
        ids: Vec<String>,
    },
    ItemsRemoved {
        ids: Vec<String>,
    },
    SpacesChanged {},
    JobsChanged {
        #[serde(rename = "itemIds")]
        item_ids: Vec<String>,
    },
    LibraryReplaced {},
    SearchIndexReady {},
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentItemSummary {
    pub id: String,
    pub kind: ItemKind,
    pub title: String,
    pub url: Option<String>,
    pub excerpt: String,
    pub saved_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentItemFile {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentItem {
    #[serde(flatten)]
    pub summary: AgentItemSummary,
    pub note: String,
    pub text: String,
    pub text_offset: u64,
    pub text_length: u64,
    pub next_text_offset: Option<u64>,
    pub attribution: Option<String>,
    pub spaces: Vec<String>,
    pub file: Option<AgentItemFile>,
    pub has_image: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSpace {
    pub id: String,
    pub name: String,
    pub smart: bool,
    pub item_count: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentFile {
    pub file_name: String,
    pub mime_type: String,
    #[serde(with = "crate::models::serde_bytes_b64")]
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentSavedStatus {
    Created,
    Existing,
    Restored,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSaved {
    pub id: String,
    pub status: AgentSavedStatus,
}

pub(crate) mod serde_bytes_b64 {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(crate) fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(bytes))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<u8>, D::Error> {
        let encoded = String::deserialize(deserializer)?;
        STANDARD.decode(encoded).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_shows_its_caption_or_only_readable_text() {
        let mut card: LibraryCard = serde_json::from_value(serde_json::json!({
            "id": "a", "kind": "image", "title": null, "description": null,
            "sourceUrl": null, "sourceLabel": null, "localAssetPath": null,
            "thumbnailPath": null, "ocrText": "l1 ||| Zx 7 qq ~ rn 4O", "createdAt": 0,
            "archived": false, "metadata": {}, "hasArticleContent": false, "updatedAt": 0
        }))
        .expect("a card");
        assert_eq!(card.info_text(), "", "stray marks are not words");

        "PLEASE KEEP THIS DOOR CLOSED".clone_into(&mut card.ocr_text);
        assert_eq!(card.info_text(), "PLEASE KEEP THIS DOOR CLOSED");

        card.description = Some("A wolf standing in snow.".to_owned());
        assert_eq!(card.info_text(), "A wolf standing in snow.");

        "pdf".clone_into(&mut card.kind);
        assert_eq!(card.info_text(), "PLEASE KEEP THIS DOOR CLOSED");
    }

    #[test]
    fn item_kind_matches_wire_names() {
        for kind in ItemKind::ALL {
            let serialized = serde_json::to_string(&kind).expect("serialize");
            assert_eq!(serialized, format!("\"{}\"", kind.as_str()));
            assert_eq!(ItemKind::parse(kind.as_str()), Some(kind));
        }
    }

    #[test]
    fn library_change_uses_tag_discriminant() {
        let change = LibraryChange::JobsChanged {
            item_ids: vec!["a".to_owned(), "b".to_owned()],
        };
        let value = serde_json::to_value(&change).expect("serialize");
        assert_eq!(value["_tag"], "JobsChanged");
        assert_eq!(value["itemIds"], serde_json::json!(["a", "b"]));
        let back: LibraryChange = serde_json::from_value(value).expect("deserialize");
        assert_eq!(back, change);
    }

    #[test]
    fn card_scope_space_round_trips() {
        let scope = CardScope::Space {
            space_id: "sp_1".to_owned(),
        };
        let value = serde_json::to_value(&scope).expect("serialize");
        assert_eq!(value["_tag"], "Space");
        assert_eq!(value["spaceId"], "sp_1");
        let back: CardScope = serde_json::from_value(value).expect("deserialize");
        assert_eq!(back, scope);
    }

    #[test]
    fn zero_alloc_enum_parsers_and_static_as_str_round_trip_case_insensitively() {
        for kind in ItemKind::ALL {
            let mixed = format!("  {}  ", kind.as_str().to_ascii_uppercase());
            assert_eq!(ItemKind::parse(&mixed), Some(kind));
        }
        assert_eq!(ItemKind::parse("unknown"), None);

        for color in SpaceColor::ALL {
            let mixed = format!(" {} ", color.as_str().to_ascii_uppercase());
            assert_eq!(SpaceColor::parse(&mixed), Some(color));
        }
        assert_eq!(SpaceColor::parse("teal"), None);

        for sk in [SpaceKind::Smart, SpaceKind::Regular] {
            assert_eq!(SpaceKind::parse(sk.as_str()), Some(sk));
            assert_eq!(
                SpaceKind::parse(&sk.as_str().to_ascii_uppercase()),
                Some(sk)
            );
        }
        assert_eq!(SpaceKind::parse("other"), None);

        for js in [
            JobStatus::Pending,
            JobStatus::Processing,
            JobStatus::Completed,
            JobStatus::Failed,
        ] {
            assert_eq!(JobStatus::parse(js.as_str()), Some(js));
            assert_eq!(
                JobStatus::parse(&js.as_str().to_ascii_uppercase()),
                Some(js)
            );
        }
        assert_eq!(JobStatus::parse("cancelled"), None);
    }
}
