//! Platform-agnostic persistence bridge invoked by [`crate::state::InklingApp`] mutations.

use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
use inkling_db::repo::items::{LinkImportRecord, NewImportedLink};
use inkling_protocol::{
    LastLinkImport, LibraryCard, LinkImportUndo, Space, SpaceColor, SpaceQuery,
};

use crate::state::{AiApp, LibraryAnswer, LibraryStore, UpdateChannel, UpdateOffer};

/// Async persistence bridge invoked by [`crate::state::InklingApp`] mutations.
pub trait PersistenceSink: Send + Sync {
    /// Returns once everything written before this call is stored. Quitting waits on it, so
    /// it must not be called from the runtime that does the writing.
    fn flush(&self) {}
    fn save_setting(&self, key: &str, value: &str);
    fn create_note(&self, card: &LibraryCard, body: &str);
    fn create_quote(&self, card: &LibraryCard, body: &str);
    /// Saves a link. `title` is one the person or an import gave; without it the
    /// page's own title is used once it has been read.
    fn capture_url(&self, card: &LibraryCard, title: Option<String>);
    /// Writes the fields that are `Some` and leaves the rest as stored. An empty
    /// title clears it.
    fn update_item(
        &self,
        id: &str,
        title: Option<String>,
        body: Option<String>,
        note: Option<String>,
    );
    fn set_archived(&self, id: &str, archived: bool);
    fn delete_item(&self, id: &str);
    fn empty_trash(&self);
    fn remove_samples(&self);
    fn create_space(&self, space: &Space);
    fn update_space(&self, id: &str, name: Option<String>, color: Option<SpaceColor>);
    fn update_space_query(&self, id: &str, query: &SpaceQuery);
    fn delete_space(&self, id: &str);
    fn reorder_spaces(&self, ids: &[String]);
    fn set_space_membership(&self, space_id: &str, item_id: &str, member: bool);

    /// Saves links from another app, and records them as the import Undo takes back.
    #[cfg(not(target_arch = "wasm32"))]
    fn import_links(&self, _record: LinkImportRecord, _links: Vec<NewImportedLink>) {}

    /// The last import, while any of its links is still as it arrived.
    fn last_link_import(&self) -> Option<LastLinkImport> {
        None
    }

    /// Removes the links of `batch` that are still as they arrived.
    fn undo_link_import(&self, _batch: &str) -> Result<LinkImportUndo, String> {
        Err("Undo requires a connected local library.".to_owned())
    }

    /// Writes a backup into a new folder inside `destination` and returns a status summary.
    fn export_backup(&self, _destination: &Path) -> Result<String, String> {
        Err("Backup export requires a connected local library.".to_owned())
    }

    /// Lets the person choose part of the screen and saves it, into `space` when one is open.
    fn take_screenshot(&self, _space: Option<&str>) -> Result<(), String> {
        Err("Screenshots need the desktop app.".to_owned())
    }

    /// Starts or stops saving new pictures from the screenshots folder.
    fn set_screenshot_import(&self, _enabled: bool) {}

    /// Adds inkling to an AI app, or takes it out.
    fn set_ai_app(&self, _app: AiApp, _on: bool) {}

    /// Looks again at which AI apps have inkling.
    fn refresh_ai_apps(&self) {}

    /// Takes in an `inkling://` link; what to show for it arrives through the feed.
    fn open_link(&self, _url: &str) {}

    /// Answers a browser asking to connect. `Ok(false)` means it had stopped asking.
    fn answer_pairing(&self, _request: &str, _allow: bool) -> Result<bool, String> {
        Err("Connecting a browser requires a connected local library.".to_owned())
    }

    /// Makes every connected browser ask again.
    fn disconnect_browsers(&self) -> Result<(), String> {
        Err("Disconnecting browsers requires a connected local library.".to_owned())
    }

    /// When the last backup was made and what it held, in words.
    fn last_backup(&self) -> Option<String> {
        None
    }

    /// Restores the backup in `folder`, and returns a status summary with the library
    /// as it then is.
    fn restore_backup(&self, _folder: &Path) -> Result<(String, LibraryStore), String> {
        Err("Restore requires a connected local library.".to_owned())
    }

    /// Asks for `query` by words and by meaning. The answer arrives in [`Self::take_answers`].
    fn request_search(&self, _query: &str) {}

    /// Asks what the Trail `space_id` holds now. The answer arrives in [`Self::take_answers`].
    fn request_trail(&self, _space_id: &str) {}

    /// Asks which items mean something like `id`. The answer arrives in [`Self::take_answers`].
    fn request_similar(&self, _id: &str) {}

    /// Asks for the article `id` with its shape. The answer arrives in [`Self::take_answers`].
    fn request_article(&self, _id: &str) {}

    /// Saves each file as the kind it is and queues the jobs that read it.
    fn add_files(&self, _files: &[std::path::PathBuf], _pile: Option<String>) {}

    /// [`PersistenceSink::add_files`] for a file that exists only in memory,
    /// such as a pasted picture.
    fn add_file_bytes(&self, _name: &str, _bytes: &[u8], _pile: Option<String>) {}

    /// The answers that arrived since the last call.
    fn take_answers(&self) -> Vec<LibraryAnswer> {
        Vec::new()
    }

    /// Runs an asynchronous or blocking software update check for `channel`.
    fn check_updates(&self, _channel: UpdateChannel) -> Option<String> {
        None
    }

    fn set_update_channel(&self, _channel: UpdateChannel) {}

    fn set_automatic_updates(&self, _enabled: bool) {}

    /// Downloads or installs `offer` without blocking; progress arrives as state changes.
    fn start_update(&self, _offer: &UpdateOffer) {}

    fn cancel_update(&self) {}
}
