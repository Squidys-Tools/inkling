//! Quick Capture and New Space form submission handlers on [`InklingApp`].

use inkling_core::url_key;
use inkling_protocol::{CardMetadata, ItemKind, LibraryCard, Space, SpaceKind, SpaceQuery};
use uuid::Uuid;

use super::app::ALREADY_SAVED;
use super::{CaptureTab, InklingApp, Route, ToastNotice, kind_name, now_epoch_ms};

pub(super) fn validate_http_url(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let normalized = if lower.starts_with("http://") || lower.starts_with("https://") {
        trimmed.to_owned()
    } else if lower.contains("://")
        || lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("file:")
    {
        return None;
    } else if trimmed.contains('.') {
        format!("https://{trimmed}")
    } else {
        return None;
    };

    let after_scheme = normalized.split("://").nth(1)?;
    let authority = after_scheme.split(['/', '?', '#']).next()?;
    let host_only = authority.split('@').next_back()?;
    let host = host_only.split(':').next()?;
    if host.is_empty()
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains("..")
        || (!host.contains('.') && !host.eq_ignore_ascii_case("localhost"))
    {
        return None;
    }
    let label = host.trim_start_matches("www.").to_owned();
    Some((normalized, label))
}

fn normalize_url_for_dedupe(url: &str) -> String {
    url.trim().trim_end_matches('/').to_ascii_lowercase()
}

fn url_host(url: &str) -> String {
    url.split("://")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .unwrap_or("web")
        .trim_start_matches("www.")
        .to_owned()
}

impl InklingApp {
    /// Submits the currently active Capture tab (Note, Quote, URL, or Import).
    pub fn submit_capture(&mut self, tab: CaptureTab) {
        self.capture.validation_error = None;
        let now = now_epoch_ms();
        match tab {
            CaptureTab::Note => self.submit_note_capture(now),
            CaptureTab::Quote => self.submit_quote_capture(now),
            CaptureTab::Url => self.submit_url_capture(now),
            CaptureTab::Import => self.submit_import_capture(now),
        }
    }

    fn submit_note_capture(&mut self, now: i64) {
        let body = self.capture.note_body.text.trim().to_owned();
        if body.is_empty() {
            self.capture.validation_error = Some("Write a note before saving.".to_owned());
            return;
        }
        let raw_title = self.capture.note_title.text.trim().to_owned();
        let title = if raw_title.is_empty() {
            body.lines().find(|l| !l.trim().is_empty()).map(|l| {
                l.trim()
                    .trim_start_matches('#')
                    .trim()
                    .chars()
                    .take(80)
                    .collect()
            })
        } else {
            Some(raw_title)
        };
        let id = Uuid::now_v7().to_string();
        let card = LibraryCard {
            id: id.clone(),
            kind: ItemKind::Note.as_str().to_owned(),
            title,
            description: Some(body.chars().take(200).collect()),
            source_url: None,
            source_label: Some("Quick note".to_owned()),
            local_asset_path: None,
            thumbnail_path: None,
            palette: None,
            ocr_text: String::new(),
            created_at: now,
            updated_at: now,
            archived: false,
            has_article_content: false,
            metadata: CardMetadata::default(),
        };
        if let Some(ref sink) = self.persistence {
            sink.create_note(&card, &body);
        }
        let active_space = self.active_regular_space_id();
        self.library.bodies.insert(id.clone(), body);
        self.library.cards.insert(0, card);
        if let Some(sid) = active_space {
            self.assign_item_to_space(&sid, &id);
        }
        self.capture.reset();
        self.modal = None;
        self.toast = Some(ToastNotice::info("Saved note to library."));
    }

    fn submit_quote_capture(&mut self, now: i64) {
        let quote = self.capture.quote_text.text.trim().to_owned();
        if quote.is_empty() {
            self.capture.validation_error = Some("Enter quote text before saving.".to_owned());
            return;
        }
        let attribution = self.capture.quote_attribution.text.trim().to_owned();
        let source_url = self.capture.quote_source_url.text.trim().to_owned();
        let id = Uuid::now_v7().to_string();
        let card = LibraryCard {
            id: id.clone(),
            kind: ItemKind::Quote.as_str().to_owned(),
            title: Some(quote.clone()),
            description: (!attribution.is_empty()).then_some(attribution),
            source_url: (!source_url.is_empty()).then_some(source_url),
            source_label: Some("Quote".to_owned()),
            local_asset_path: None,
            thumbnail_path: None,
            palette: None,
            ocr_text: String::new(),
            created_at: now,
            updated_at: now,
            archived: false,
            has_article_content: false,
            metadata: CardMetadata::default(),
        };
        if let Some(ref sink) = self.persistence {
            sink.create_quote(&card, &quote);
        }
        let active_space = self.active_regular_space_id();
        self.library.bodies.insert(id.clone(), quote);
        self.library.cards.insert(0, card);
        if let Some(sid) = active_space {
            self.assign_item_to_space(&sid, &id);
        }
        self.capture.reset();
        self.modal = None;
        self.toast = Some(ToastNotice::info("Saved quote to library."));
    }

    fn submit_url_capture(&mut self, now: i64) {
        let raw_url = self.capture.url_input.text.trim().to_owned();
        let Some((normalized, host)) = validate_http_url(&raw_url) else {
            self.capture.validation_error =
                Some("Enter a valid http:// or https:// URL with a hostname.".to_owned());
            return;
        };
        if let Some(id) = self.saved_page(&normalized) {
            self.open_saved(id);
            return;
        }
        let raw_title = self.capture.url_title.text.trim().to_owned();
        let typed_title = (!raw_title.is_empty()).then_some(raw_title);
        let title = typed_title.clone().unwrap_or_else(|| host.clone());
        let id = Uuid::now_v7().to_string();
        let card = LibraryCard {
            id: id.clone(),
            kind: ItemKind::Article.as_str().to_owned(),
            title: Some(title),
            description: Some(format!("Saved from {host}")),
            source_url: Some(normalized),
            source_label: Some(host),
            local_asset_path: None,
            thumbnail_path: None,
            palette: None,
            ocr_text: String::new(),
            created_at: now,
            updated_at: now,
            archived: false,
            has_article_content: false,
            metadata: CardMetadata::default(),
        };
        if let Some(ref sink) = self.persistence {
            sink.capture_url(&card, typed_title);
        }
        let active_space = self.active_regular_space_id();
        self.library.cards.insert(0, card);
        if let Some(sid) = active_space {
            self.assign_item_to_space(&sid, &id);
        }
        self.capture.reset();
        self.modal = None;
        self.toast = Some(ToastNotice::info("Saved web link to library."));
    }

    /// The card for the page at `url`, however it was written; one in the Trash counts.
    fn saved_page(&self, url: &str) -> Option<String> {
        let key = url_key(url)?;
        let writing = [ItemKind::Note.as_str(), ItemKind::Quote.as_str()];
        self.library
            .cards
            .iter()
            .filter(|card| {
                card.metadata.sample != Some(true) && !writing.contains(&card.kind.as_str())
            })
            .filter(|card| card.source_url.as_deref().and_then(url_key).as_ref() == Some(&key))
            .min_by_key(|card| (card.archived, card.created_at))
            .map(|card| card.id.clone())
    }

    /// Opens what was saved again: out of the Trash, and into the open Pile.
    fn open_saved(&mut self, id: String) {
        if self
            .library
            .card_by_id(&id)
            .is_some_and(|card| card.archived)
        {
            self.set_item_archived(&id, false);
        }
        if let Some(pile) = self.active_regular_space_id() {
            self.assign_item_to_space(&pile, &id);
        }
        self.capture.reset();
        self.modal = None;
        self.toast = Some(ToastNotice::info(ALREADY_SAVED));
        self.open_item(id);
    }

    fn submit_import_capture(&mut self, now: i64) {
        let raw = self.capture.import_urls.text.clone();
        let parsed = inkling_bookmarks::parse_export(&raw);
        if parsed.links.is_empty() {
            self.capture.validation_error = Some(
                "Paste URLs, Markdown links, Netscape HTML bookmarks, or CSV rows.".to_owned(),
            );
            return;
        }
        let mut seen: std::collections::HashSet<String> = self
            .library
            .cards
            .iter()
            .filter_map(|c| c.source_url.as_deref())
            .map(normalize_url_for_dedupe)
            .collect();
        let active_space = self.active_regular_space_id();
        let source_name = parsed.source.display_name();
        let mut imported = 0_usize;
        let mut skipped = 0_usize;
        for link in parsed.links {
            let Some((normalized, _)) = validate_http_url(&link.url) else {
                skipped += 1;
                continue;
            };
            if !seen.insert(normalize_url_for_dedupe(&normalized)) {
                skipped += 1;
                continue;
            }
            let host = url_host(&normalized);
            let given_title = link.title.filter(|t| !t.trim().is_empty());
            let title = given_title.clone().unwrap_or_else(|| host.clone());
            let id = Uuid::now_v7().to_string();
            let card = LibraryCard {
                id: id.clone(),
                kind: ItemKind::Article.as_str().to_owned(),
                title: Some(title),
                description: Some(format!("Imported from {source_name}")),
                source_url: Some(normalized),
                source_label: Some(host),
                local_asset_path: None,
                thumbnail_path: None,
                palette: None,
                ocr_text: String::new(),
                created_at: now,
                updated_at: now,
                archived: false,
                has_article_content: false,
                metadata: CardMetadata::default(),
            };
            if let Some(ref sink) = self.persistence {
                sink.capture_url(&card, given_title);
            }
            self.library.cards.insert(0, card);
            if let Some(ref sid) = active_space {
                self.assign_item_to_space(sid, &id);
            }
            imported += 1;
        }
        if imported == 0 {
            self.capture.validation_error = Some(
                "All pasted bookmarks were already in your library or invalid URLs.".to_owned(),
            );
            return;
        }
        self.capture.reset();
        self.modal = None;
        let summary = if skipped > 0 {
            format!(
                "Imported {imported} bookmark(s) ({source_name}); skipped {skipped} duplicate/invalid."
            )
        } else {
            format!("Imported {imported} bookmark(s) ({source_name}).")
        };
        self.toast = Some(ToastNotice::info(summary));
    }

    /// Creates a new Space from `self.new_space`.
    pub fn submit_new_space(&mut self) {
        let name = self.new_space.name.text.trim().to_owned();
        let kind = kind_name(self.new_space.kind);
        if name.is_empty() {
            self.new_space.validation_error = Some(format!("Give this {kind} a name."));
            return;
        }
        let kind = super::kind_name(self.new_space.kind);
        if self
            .library
            .spaces
            .iter()
            .any(|sp| sp.name.eq_ignore_ascii_case(&name))
        {
            self.new_space.validation_error =
                Some(format!("A {kind} named “{name}” already exists."));
            return;
        }
        let now = now_epoch_ms();
        let query_text = self.new_space.smart_text.text.trim().to_owned();
        if self.new_space.kind == SpaceKind::Smart
            && self.new_space.smart_kind.is_none()
            && query_text.is_empty()
        {
            self.new_space.validation_error =
                Some("Trails need a keyword query or an item type filter.".to_owned());
            return;
        }
        let query = if self.new_space.kind == SpaceKind::Smart {
            SpaceQuery {
                kind: self.new_space.smart_kind.map(|k| k.as_str().to_owned()),
                text: (!query_text.is_empty()).then_some(query_text),
            }
        } else {
            SpaceQuery::default()
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
        let position = (self.library.spaces.len() as i64) + 1;
        let space = Space {
            id: Uuid::now_v7().to_string(),
            name: name.clone(),
            color: self.new_space.color,
            kind: self.new_space.kind,
            query,
            position,
            created_at: now,
            updated_at: now,
            item_count: Some(0),
        };
        if let Some(ref sink) = self.persistence {
            sink.create_space(&space);
        }
        let id = space.id.clone();
        self.library.spaces.push(space);
        self.new_space.reset();
        self.modal = None;
        self.navigate(Route::Space(id));
        self.toast = Some(ToastNotice::info(format!("Created {kind} “{name}”.")));
    }
}
