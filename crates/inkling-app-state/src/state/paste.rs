//! What Ctrl+V or Cmd+V saves when no text field has the keyboard.

use rune::{ClipboardContent, TextEdit};

use super::{
    CaptureForm, CaptureTab, InklingApp, Route, ToastNotice, capture_submit::validate_http_url,
};

impl InklingApp {
    /// Saves what was pasted while the library shows: files as they are, a
    /// copied picture as an image, an address as a link and other words as a
    /// note.
    pub fn paste(&mut self, content: &ClipboardContent) {
        if self.modal.is_some() || !matches!(self.route, Route::Everything | Route::Space(_)) {
            return;
        }
        if !content.files().is_empty() {
            self.add_files(content.files());
        } else if let Some(image) = content.image() {
            self.add_picture(image.png());
        } else {
            self.save_pasted_text(content.text().trim());
        }
    }

    /// Saves what was typed into the add tile: a link as a link, anything else as a note.
    pub fn submit_add_tile(&mut self) {
        let words = std::mem::replace(&mut self.add_tile, TextEdit::new(""));
        self.save_pasted_text(words.text.trim());
    }

    fn add_picture(&mut self, png: &[u8]) {
        if let Some(ref sink) = self.persistence {
            sink.add_file_bytes("Pasted image.png", png, self.active_regular_space_id());
        } else {
            self.toast = Some(ToastNotice::error("No local library to add files to."));
        }
    }

    /// Saves text the way the capture dialog would, leaving its drafts alone.
    fn save_pasted_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let draft = std::mem::take(&mut self.capture);
        let tab = if looks_like_link(text) {
            self.capture = CaptureForm {
                url_input: TextEdit::new(text),
                ..CaptureForm::default()
            };
            CaptureTab::Url
        } else {
            self.capture = CaptureForm {
                note_body: TextEdit::new(text),
                ..CaptureForm::default()
            };
            CaptureTab::Note
        };
        self.submit_capture(tab);
        self.capture = draft;
    }
}

/// Whether pasted text is a web address: `http(s)://…`, or a domain such as
/// `example.com/page`. Anything with a space in it is writing.
fn looks_like_link(text: &str) -> bool {
    if validate_http_url(text).is_none() {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return true;
    }
    let authority = lower.split('/').next().unwrap_or_default();
    let (host, port) = authority.split_once(':').unwrap_or((authority, "0"));
    port.parse::<u16>().is_ok()
        && host.rsplit_once('.').is_some_and(|(name, ending)| {
            ending.len() >= 2
                && ending.bytes().all(|byte| byte.is_ascii_lowercase())
                && name.split('.').all(|label| {
                    !label.is_empty()
                        && label
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                })
        })
}

#[cfg(test)]
mod tests {
    use super::looks_like_link;

    #[test]
    fn only_addresses_read_as_links() {
        for link in [
            "https://example.com/a?b=1",
            "HTTP://localhost:3000",
            "example.com",
            "news.example.co.uk:8080/story",
        ] {
            assert!(looks_like_link(link), "{link}");
        }
        for writing in [
            "see https://example.com",
            "3.14",
            "e.g.",
            "me@example.com",
            "milk, eggs",
            "javascript:alert(1)",
        ] {
            assert!(!looks_like_link(writing), "{writing}");
        }
    }
}
