//! Bulk bookmark/link import with dry-run summary, batch tracking, and selective undo.

use crate::SyncError;
use inkling_core::{new_id, now_millis, parse_safe_http_url};
use inkling_db::LibraryDb;
use inkling_db::entities::item;
use inkling_protocol::rpc::{CaptureUrlInput, ImportLinksInput, UpdateItemInput};
use inkling_protocol::{LinkImportReport, LinkImportUndo};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde_json::{Map, Value};
use std::collections::HashSet;

async fn load_active_source_urls(db: &LibraryDb) -> Result<HashSet<String>, SyncError> {
    let rows = item::Entity::find()
        .filter(item::Column::Archived.eq(0))
        .all(db.conn())
        .await?;
    let mut urls = HashSet::with_capacity(rows.len());
    for row in rows {
        if let Some(url) = row.source_url {
            urls.insert(url);
        }
    }
    Ok(urls)
}

fn build_import_metadata_patch(
    batch_id: &str,
    from: &str,
    tags: Option<Vec<String>>,
) -> Map<String, Value> {
    let mut patch = Map::new();
    patch.insert("importBatch".to_owned(), Value::String(batch_id.to_owned()));
    patch.insert("importFrom".to_owned(), Value::String(from.to_owned()));
    patch.insert(
        "importUntouchedAt".to_owned(),
        Value::Number(now_millis().into()),
    );
    if let Some(tags) = tags {
        patch.insert(
            "tags".to_owned(),
            Value::Array(tags.into_iter().map(Value::String).collect()),
        );
    }
    patch
}

/// Imports external links into the library, deduplicating identical normalized URLs
/// within the same batch as well as against already-saved items.
pub async fn import_links(
    db: &LibraryDb,
    input: ImportLinksInput,
) -> Result<LinkImportReport, SyncError> {
    let dry_run = input.dry_run.unwrap_or(false);
    let batch_id = new_id();
    let mut added = 0u64;
    let mut existing = 0u64;
    let mut rejected = 0u64;
    let mut seen_urls = HashSet::with_capacity(input.links.len());
    let existing_urls = if dry_run {
        load_active_source_urls(db).await?
    } else {
        HashSet::new()
    };
    let capture_source = (!dry_run).then(|| format!("import:{}", input.from));

    for link in input.links {
        let Ok(parsed) = parse_safe_http_url(&link.url) else {
            rejected += 1;
            continue;
        };
        if seen_urls.contains(parsed.as_str()) {
            existing += 1;
            continue;
        }
        let normalized: String = parsed.into();
        if dry_run {
            if existing_urls.contains(&normalized) {
                existing += 1;
            } else {
                added += 1;
            }
            seen_urls.insert(normalized);
            continue;
        }
        seen_urls.insert(normalized.clone());

        let captured = db
            .capture_url(CaptureUrlInput {
                source_url: normalized,
                capture_source: capture_source.clone(),
                title: link.title,
            })
            .await?;
        if captured.existing {
            existing += 1;
            continue;
        }

        let patch = build_import_metadata_patch(&batch_id, &input.from, link.tags);
        let _ = db
            .update_item(UpdateItemInput {
                id: captured.detail.id,
                title: None,
                description: None,
                body: None,
                body_format: None,
                note: link.note,
                source_url: None,
                source_label: None,
                local_asset_path: None,
                thumbnail_path: None,
                metadata: None,
                metadata_patch: Some(patch),
            })
            .await?;
        added += 1;
    }

    Ok(LinkImportReport {
        batch: (!dry_run && added > 0).then_some(batch_id),
        added,
        existing,
        rejected,
    })
}

/// Removes untouched links from `batch`, preserving any item the user edited, archived, or filed.
pub async fn undo_link_import(db: &LibraryDb, batch: &str) -> Result<LinkImportUndo, SyncError> {
    let rows = item::Entity::find().all(db.conn()).await?;
    let mut removed = Vec::new();
    let mut kept = 0u64;
    let can_substring_filter = !batch.contains(['"', '\\']);

    for row in rows {
        if can_substring_filter && !row.metadata.contains(batch) {
            continue;
        }
        let meta: Map<String, Value> = serde_json::from_str(&row.metadata).unwrap_or_default();
        if meta.get("importBatch").and_then(Value::as_str) != Some(batch) {
            continue;
        }
        let spaces = db.item_spaces(&row.id).await?;
        let user_touched = row.archived != 0 || !spaces.is_empty() || !row.note.is_empty();
        if user_touched {
            kept += 1;
        } else {
            db.delete_item(&row.id).await?;
            removed.push(row.id);
        }
    }

    Ok(LinkImportUndo { removed, kept })
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_protocol::rpc::{CreateNoteInput, ImportedLink};

    fn link(url: &str) -> ImportedLink {
        ImportedLink {
            url: url.to_owned(),
            title: None,
            saved_at: None,
            tags: None,
            folder: None,
            note: None,
        }
    }

    #[tokio::test]
    async fn deduplicates_identical_urls_within_single_batch_in_dry_run_and_commit() {
        let db = LibraryDb::open_in_memory().await.expect("db");
        let links = vec![
            link("https://example.com/article"),
            link("https://EXAMPLE.COM/article"),
            link("https://example.com/other"),
        ];

        let dry = import_links(
            &db,
            ImportLinksInput {
                from: "Bookmarks".to_owned(),
                dry_run: Some(true),
                links: links.clone(),
            },
        )
        .await
        .expect("dry run");
        assert_eq!(dry.added, 2);
        assert_eq!(dry.existing, 1);
        assert_eq!(dry.rejected, 0);
        assert!(dry.batch.is_none());

        let committed = import_links(
            &db,
            ImportLinksInput {
                from: "Bookmarks".to_owned(),
                dry_run: Some(false),
                links,
            },
        )
        .await
        .expect("commit");
        assert_eq!(committed.added, 2);
        assert_eq!(committed.existing, 1);
        assert_eq!(committed.rejected, 0);
        assert!(committed.batch.is_some());
    }

    #[tokio::test]
    async fn dry_run_detects_existing_library_urls_and_undo_ignores_unrelated_items() {
        let db = LibraryDb::open_in_memory().await.expect("db");
        let _ = db
            .create_note(CreateNoteInput {
                title: Some("Unrelated Note".to_owned()),
                body: "keep me".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");

        let first = import_links(
            &db,
            ImportLinksInput {
                from: "Pocket".to_owned(),
                dry_run: Some(false),
                links: vec![link("https://example.com/saved")],
            },
        )
        .await
        .expect("first import");
        assert_eq!(first.added, 1);
        let batch = first.batch.expect("batch");

        let dry = import_links(
            &db,
            ImportLinksInput {
                from: "Pocket".to_owned(),
                dry_run: Some(true),
                links: vec![
                    link("https://example.com/saved"),
                    link("https://example.com/fresh"),
                ],
            },
        )
        .await
        .expect("dry run");
        assert_eq!(dry.existing, 1);
        assert_eq!(dry.added, 1);

        let undo = undo_link_import(&db, &batch).await.expect("undo");
        assert_eq!(undo.removed.len(), 1);
        assert_eq!(undo.kept, 0);
    }
}
