//! Library backup/restore, bulk bookmark/link import with selective undo,
//! and companion inbox capture draining.

pub mod backup;
pub mod earlier;
pub mod inbox;
pub mod links;

pub use backup::{
    LastExport, ZipArchiveSummary, export_library, import_library, last_export,
    validate_archive_entry_path, validate_zip_import_bytes,
};
pub use earlier::{adopt_earlier_library, has_earlier_library, repair_earlier_link_kinds};
pub use inbox::drain_inbox;
pub use links::{import_links, last_link_import, link_import_undo_plan, undo_link_import};

use inkling_db::DbError;
use inkling_protocol::LibraryError;
use std::io;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SyncError {
    #[error("database error: {0}")]
    Db(#[from] DbError),
    #[error("orm error: {0}")]
    Orm(#[from] sea_orm::DbErr),
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
    #[error("json codec error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsafe archive or asset path: {0}")]
    UnsafePath(String),
    #[error("import safety limit exceeded: {0}")]
    ImportLimitExceeded(String),
    #[error("invalid import archive: {0}")]
    InvalidArchive(String),
}

impl From<SyncError> for LibraryError {
    fn from(err: SyncError) -> Self {
        Self::new(err.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_core::LibraryPaths;
    use inkling_db::LibraryDb;
    use inkling_db::entities::item;
    use inkling_protocol::rpc::{CreateNoteInput, ImportLinksInput, ImportedLink, UpdateItemInput};
    use inkling_protocol::{CaptureIntentPayloadV1, CaptureIntentV1, TextNoteCapturePayloadV1};
    use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
    use std::fs;
    use std::path::Path;
    use tempfile::tempdir;

    #[tokio::test]
    async fn export_and_import_round_trip_skips_duplicates() {
        let src_dir = tempdir().expect("src");
        let export_dir = tempdir().expect("export");
        let paths = LibraryPaths::new(src_dir.path());
        paths.ensure_dirs().expect("dirs");

        let db1 = LibraryDb::open_in_memory().await.expect("db1");
        let _ = db1
            .create_note(CreateNoteInput {
                title: Some("Saved Note".to_owned()),
                body: "portable".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");

        let exported = export_library(&db1, &paths, export_dir.path(), 0)
            .await
            .expect("export");
        assert_eq!(exported.items, 1);

        let dst_dir = tempdir().expect("dst");
        let paths2 = LibraryPaths::new(dst_dir.path());
        paths2.ensure_dirs().expect("dirs");
        let db2 = LibraryDb::open_in_memory().await.expect("db2");
        let first = import_library(&db2, &paths2, Path::new(&exported.directory))
            .await
            .expect("import 1");
        assert_eq!(first.imported_items, 1);
        assert_eq!(first.skipped_duplicate_items, 0);

        let second = import_library(&db2, &paths2, Path::new(&exported.directory))
            .await
            .expect("import 2");
        assert_eq!(second.imported_items, 0);
        assert_eq!(second.skipped_duplicate_items, 1);
    }

    #[tokio::test]
    async fn link_import_rejects_ssrf_and_selective_undo_keeps_edited_items() {
        let db = LibraryDb::open_in_memory().await.expect("db");
        let report = import_links(
            &db,
            ImportLinksInput {
                from: "Pocket".to_owned(),
                dry_run: Some(false),
                links: vec![
                    ImportedLink {
                        url: "https://example.com/a".to_owned(),
                        title: Some("A".to_owned()),
                        saved_at: None,
                        tags: None,
                        folder: None,
                        note: None,
                    },
                    ImportedLink {
                        url: "https://example.com/b".to_owned(),
                        title: Some("B".to_owned()),
                        saved_at: None,
                        tags: None,
                        folder: None,
                        note: Some("what Pocket held".to_owned()),
                    },
                    ImportedLink {
                        url: "http://127.0.0.1/secret".to_owned(),
                        title: None,
                        saved_at: None,
                        tags: None,
                        folder: None,
                        note: None,
                    },
                ],
            },
        )
        .await
        .expect("import links");
        assert_eq!(report.added, 2);
        assert_eq!(report.rejected, 1);

        let batch = report.batch.expect("batch id");
        // The export's note is not the person's; renaming one is what makes it theirs.
        let renamed = item::Entity::find()
            .filter(item::Column::SourceUrl.eq("https://example.com/b"))
            .one(db.conn())
            .await
            .expect("query")
            .expect("b");
        assert_eq!(renamed.note, "");
        db.update_item_from_user(UpdateItemInput {
            id: renamed.id,
            title: Some("My B".to_owned()),
            description: None,
            body: None,
            body_format: None,
            note: None,
            source_url: None,
            source_label: None,
            local_asset_path: None,
            thumbnail_path: None,
            metadata: None,
            metadata_patch: None,
        })
        .await
        .expect("rename");
        let undo = undo_link_import(&db, &batch).await.expect("undo");
        assert_eq!(undo.removed.len(), 1);
        assert_eq!(undo.kept, 1);
    }

    #[tokio::test]
    async fn drains_inbox_intent_files_atomically() {
        let dir = tempdir().expect("dir");
        let paths = LibraryPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");
        let db = LibraryDb::open_in_memory().await.expect("db");

        let intent = CaptureIntentV1 {
            version: 1,
            received_at: "2026-12-27T00:00:00Z".to_owned(),
            source: "companion".to_owned(),
            payload: CaptureIntentPayloadV1::Note(TextNoteCapturePayloadV1 {
                version: 1,
                text: "Quick note from hotkey".to_owned(),
            }),
        };
        let intent_file = paths.inbox_dir().join("capture-1.json");
        fs::write(&intent_file, serde_json::to_vec(&intent).expect("ser")).expect("write");

        let drained = drain_inbox(&db, &paths).await.expect("drain");
        assert_eq!(drained.len(), 1);
        assert!(!intent_file.exists());
    }
}
