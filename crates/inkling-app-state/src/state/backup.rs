//! Writing a backup of the library, and bringing one back.

use std::path::Path;

use super::{InklingApp, LibraryStore, ToastNotice};

const NO_LIBRARY: &str = "No local library database attached.";

impl InklingApp {
    /// Writes a backup into a new folder inside `destination`.
    pub fn export_library_backup(&mut self, destination: &Path) {
        let outcome = match self.persistence {
            Some(ref sink) => sink.export_backup(destination),
            None => Err(NO_LIBRARY.to_owned()),
        };
        self.settings.last_backup_label = self
            .persistence
            .as_ref()
            .and_then(|sink| sink.last_backup());
        self.report(outcome);
    }

    /// Restores the backup in `folder` and shows what it brought back.
    pub fn restore_library_backup(&mut self, folder: &Path) {
        let outcome = match self.persistence {
            Some(ref sink) => sink.restore_backup(folder),
            None => Err(NO_LIBRARY.to_owned()),
        };
        let outcome = outcome.map(|(summary, library)| {
            // How the person was looking at the library stays as it was.
            self.library = LibraryStore {
                kind_filter: self.library.kind_filter,
                card_size: self.library.card_size,
                ..library
            };
            // A restored Trail is counted by what its search finds, like the rest.
            for space in &self.library.spaces {
                self.request_trail(&space.id);
            }
            summary
        });
        self.report(outcome);
    }

    fn report(&mut self, outcome: Result<String, String>) {
        self.toast = Some(match outcome {
            Ok(summary) => ToastNotice::info(summary),
            Err(error) => ToastNotice::error(error),
        });
    }
}
