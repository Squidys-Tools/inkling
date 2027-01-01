//! Bringing links in from another app, and taking an import back.

use std::collections::HashSet;
use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
use inkling_bookmarks::{MAX_IMPORT_BYTES, parse_export};
use inkling_bookmarks::{ParsedBookmark, ParsedExport};
use inkling_core::{display_source_label, url_key};
#[cfg(not(target_arch = "wasm32"))]
use inkling_db::repo::items::{LinkImportRecord, NewImportedLink};
use inkling_protocol::{CardMetadata, ImportedFrom, ItemKind, LastLinkImport, LibraryCard};
use uuid::Uuid;

use super::capture_submit::{is_page, validate_http_url};
use super::{InklingApp, ModalKind, Route, ToastNotice, now_epoch_ms};

/// What an export holds, read and checked against the library, before anything is saved.
#[derive(Debug, Clone, Default)]
pub struct ImportPlan {
    /// Where the links came from, as a person would say it.
    pub from: String,
    pub links: Vec<ParsedBookmark>,
    pub already_saved: usize,
    pub invalid: usize,
}

impl ImportPlan {
    /// What is about to happen, in words.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut summary = format!("{} from {}", count_links(self.links.len()), self.from);
        if self.already_saved > 0 {
            summary = format!("{summary}, {} already in your library", self.already_saved);
        }
        if self.invalid > 0 {
            summary = format!("{summary}, {} that can’t be saved", self.invalid);
        }
        summary
    }
}

/// `1 link`, `412 links`.
#[must_use]
pub fn count_links(count: usize) -> String {
    let noun = if count == 1 { "link" } else { "links" };
    format!("{count} {noun}")
}

/// What two writings of one page share, so that it is saved once.
fn page_key(url: &str) -> String {
    url_key(url).unwrap_or_else(|| url.to_owned())
}

impl InklingApp {
    pub(super) fn plan_import(&self, parsed: ParsedExport) -> ImportPlan {
        let mut seen: HashSet<String> = self
            .library
            .cards
            .iter()
            .filter(|card| is_page(card))
            .filter_map(|card| card.source_url.as_deref())
            .map(page_key)
            .collect();
        let mut plan = ImportPlan {
            from: parsed.source.display_name().to_owned(),
            ..ImportPlan::default()
        };
        for mut link in parsed.links {
            let Some((normalized, _)) = validate_http_url(&link.url) else {
                plan.invalid += 1;
                continue;
            };
            if !seen.insert(page_key(&normalized)) {
                plan.already_saved += 1;
                continue;
            }
            link.url = normalized;
            plan.links.push(link);
        }
        plan
    }

    /// Reads the export at `path` and asks before saving what is in it.
    pub fn review_import_file(&mut self, path: &Path) {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = path;
            self.toast = Some(ToastNotice::error(
                "Importing bookmark files requires the desktop app.",
            ));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let too_large = std::fs::metadata(path).is_ok_and(|file| {
                usize::try_from(file.len()).map_or(true, |n| n > MAX_IMPORT_BYTES)
            });
            if too_large {
                self.toast = Some(ToastNotice::error(
                    "That file is too large to import. The limit is 16 MB.",
                ));
                return;
            }
            let bytes = match std::fs::read(path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    self.toast = Some(ToastNotice::error(format!(
                        "That file couldn’t be read: {error}"
                    )));
                    return;
                }
            };
            let parsed = parse_export(&String::from_utf8_lossy(&bytes));
            if parsed.links.is_empty() {
                self.toast = Some(ToastNotice::error("No links were found in that file."));
                return;
            }
            let plan = self.plan_import(parsed);
            if plan.links.is_empty() {
                self.toast = Some(ToastNotice::info(
                    "Every link in that file is already in your library.",
                ));
                return;
            }
            self.pending_import = Some(plan);
            self.modal = Some(ModalKind::ConfirmImport);
        }
    }

    /// Saves the file's links the person has just agreed to.
    pub fn confirm_import(&mut self) {
        self.modal = None;
        if let Some(plan) = self.pending_import.take() {
            self.apply_import(plan, None);
        }
    }

    /// Puts the planned links in the library at once; their pages are read afterwards.
    pub(super) fn apply_import(&mut self, plan: ImportPlan, space: Option<&str>) {
        let now = now_epoch_ms();
        let batch = Uuid::now_v7().to_string();
        let added = plan.links.len();
        let mut ids = Vec::with_capacity(added);
        #[cfg(not(target_arch = "wasm32"))]
        let mut saving = Vec::with_capacity(added);
        let mut cards = Vec::with_capacity(added);
        for link in plan.links {
            let id = Uuid::now_v7().to_string();
            // Dated when it was saved there.
            let saved_at = link
                .saved_at_ms
                .filter(|saved| *saved > 0 && *saved <= now)
                .unwrap_or(now);
            let title = link.title.filter(|t| !t.trim().is_empty());
            let mut imported = ImportedFrom::new(
                &plan.from,
                &batch,
                now,
                &link.tags,
                &link.folder,
                link.note.as_deref(),
            );
            imported.space = space.map(str::to_owned);
            #[cfg(not(target_arch = "wasm32"))]
            saving.push(NewImportedLink {
                id: id.clone(),
                url: link.url.clone(),
                title: title.clone(),
                saved_at,
                imported: imported.clone(),
            });
            cards.push(LibraryCard {
                id: id.clone(),
                kind: ItemKind::Article.as_str().to_owned(),
                title,
                description: None,
                source_label: display_source_label(&link.url),
                source_url: Some(link.url),
                local_asset_path: None,
                thumbnail_path: None,
                palette: None,
                ocr_text: String::new(),
                created_at: saved_at,
                updated_at: now,
                archived: false,
                has_article_content: false,
                metadata: CardMetadata::default(),
            });
            self.library.imports.insert(id.clone(), imported);
            ids.push(id);
        }
        // Newest arrival first, as the library lists them.
        cards.reverse();
        self.library.cards.splice(0..0, cards);

        #[cfg(not(target_arch = "wasm32"))]
        if let Some(ref sink) = self.persistence {
            sink.import_links(
                LinkImportRecord {
                    batch: batch.clone(),
                    from: plan.from.clone(),
                    at: now,
                },
                saving,
            );
        }
        if let Some(sid) = space {
            for id in &ids {
                self.assign_item_to_space(sid, id);
            }
        }

        let mut summary = format!("Imported {} from {}.", count_links(added), plan.from);
        let skipped = plan.already_saved + plan.invalid;
        if skipped > 0 {
            summary = format!("{summary} Skipped {skipped} already saved or invalid.");
        }
        self.toast = Some(if self.persistence.is_some() {
            self.settings.last_import = Some(LastLinkImport {
                batch,
                from: plan.from,
                imported_at: now,
                count: added as u64,
                kept: 0,
            });
            ToastNotice::with_undo_import(summary)
        } else {
            ToastNotice::info(summary)
        });
    }

    /// The last import, in words: where from, how much and when.
    #[must_use]
    pub fn last_import_label(&self) -> Option<String> {
        let last = self.settings.last_import.as_ref()?;
        let count = usize::try_from(last.count).unwrap_or(usize::MAX);
        let when = match (now_epoch_ms() - last.imported_at) / 86_400_000 {
            ..=0 => "in the last day".to_owned(),
            1 => "1 day ago".to_owned(),
            days => format!("{days} days ago"),
        };
        Some(format!(
            "Last import · {} from {} · {when}",
            count_links(count),
            last.from
        ))
    }

    /// Asks before the last import is taken back.
    pub fn ask_to_undo_import(&mut self) {
        let Some(ref sink) = self.persistence else {
            return;
        };
        self.settings.last_import = sink.last_link_import();
        match self.settings.last_import.clone() {
            Some(last) => self.modal = Some(ModalKind::ConfirmUndoImport(last)),
            None => {
                self.toast = Some(ToastNotice::info(
                    "Nothing from that import is left to remove.",
                ));
            }
        }
    }

    /// Removes the links of the import being asked about that are still as they arrived.
    pub fn confirm_undo_import(&mut self) {
        let Some(ModalKind::ConfirmUndoImport(last)) = self.modal.take() else {
            return;
        };
        let Some(ref sink) = self.persistence else {
            return;
        };
        match sink.undo_link_import(&last.batch) {
            Ok(undone) => {
                self.forget_items(&undone.removed);
                self.settings.last_import = None;
                let mut summary = format!(
                    "Removed {} from that import.",
                    count_links(undone.removed.len())
                );
                if undone.kept > 0 {
                    summary = format!("{summary} Kept {} you had changed.", undone.kept);
                }
                self.toast = Some(ToastNotice::info(summary));
            }
            Err(error) => self.toast = Some(ToastNotice::error(error)),
        }
    }

    /// Drops deleted items from everything the window holds.
    fn forget_items(&mut self, ids: &[String]) {
        let gone: HashSet<&str> = ids.iter().map(String::as_str).collect();
        self.library
            .cards
            .retain(|card| !gone.contains(card.id.as_str()));
        for id in ids {
            self.library.bodies.remove(id);
            self.library.articles.remove(id);
            self.library.notes.remove(id);
            self.library.imports.remove(id);
            self.library.selected_ids.remove(id);
            for members in self.library.space_members.values_mut() {
                members.remove(id);
            }
        }
        if let Route::Item(ref open) = self.route
            && gone.contains(open.as_str())
        {
            self.detail_dirty = false;
            self.route = Route::Everything;
        }
    }
}
