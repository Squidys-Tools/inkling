//! Quick Capture and New Space form submission handlers on [`InklingApp`].

use super::kind_name;
use inkling_protocol::{CardMetadata, ItemKind, LibraryCard, Space, SpaceKind, SpaceQuery};
use uuid::Uuid;

use super::{CaptureTab, InklingApp, Route, ToastNotice, now_epoch_ms};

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
        self.library.bodies.insert(id, body);
        self.library.cards.insert(0, card);
        self.capture.reset();
        self.modal = None;
        self.toast = Some(ToastNotice {
            message: "Saved note to library.".to_owned(),
            is_error: false,
        });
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
        self.library.bodies.insert(id, quote);
        self.library.cards.insert(0, card);
        self.capture.reset();
        self.modal = None;
        self.toast = Some(ToastNotice {
            message: "Saved quote to library.".to_owned(),
            is_error: false,
        });
    }

    fn submit_url_capture(&mut self, now: i64) {
        let raw_url = self.capture.url_input.text.trim().to_owned();
        let normalized = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
            raw_url
        } else if !raw_url.is_empty() && raw_url.contains('.') {
            format!("https://{raw_url}")
        } else {
            self.capture.validation_error =
                Some("Enter a valid http:// or https:// URL.".to_owned());
            return;
        };
        let host = url_host(&normalized);
        let raw_title = self.capture.url_title.text.trim().to_owned();
        let title = if raw_title.is_empty() {
            host.clone()
        } else {
            raw_title
        };
        let card = LibraryCard {
            id: Uuid::now_v7().to_string(),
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
            sink.capture_url(&card);
        }
        self.library.cards.insert(0, card);
        self.capture.reset();
        self.modal = None;
        self.toast = Some(ToastNotice {
            message: "Saved web link to library.".to_owned(),
            is_error: false,
        });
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
        let count = parsed.links.len();
        let source_name = parsed.source.display_name();
        for link in parsed.links {
            let host = url_host(&link.url);
            let title = link
                .title
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| host.clone());
            let card = LibraryCard {
                id: Uuid::now_v7().to_string(),
                kind: ItemKind::Article.as_str().to_owned(),
                title: Some(title),
                description: Some(format!("Imported from {source_name}")),
                source_url: Some(link.url),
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
                sink.capture_url(&card);
            }
            self.library.cards.insert(0, card);
        }
        self.capture.reset();
        self.modal = None;
        self.toast = Some(ToastNotice {
            message: format!("Imported {count} bookmark(s) ({source_name})."),
            is_error: false,
        });
    }

    /// Creates a new Space from `self.new_space`.
    pub fn submit_new_space(&mut self) {
        let name = self.new_space.name.text.trim().to_owned();
        if name.is_empty() {
            let kind = kind_name(self.new_space.kind);
            self.new_space.validation_error = Some(format!("Give this {kind} a name."));
            return;
        }
        let now = now_epoch_ms();
        let query_text = self.new_space.smart_text.text.trim().to_owned();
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
        let created = kind_name(space.kind);
        self.library.spaces.push(space);
        self.new_space.reset();
        self.modal = None;
        self.navigate(Route::Space(id));
        self.toast = Some(ToastNotice {
            message: format!("Created {created} “{name}”."),
            is_error: false,
        });
    }
}
