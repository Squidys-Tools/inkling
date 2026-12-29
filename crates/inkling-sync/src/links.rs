//! Bulk bookmark/link import with dry-run summary, batch tracking, and selective undo.

use crate::SyncError;
use inkling_core::{new_id, now_millis, parse_safe_http_url};
use inkling_db::LibraryDb;
use inkling_db::entities::item;
use inkling_db::repo::items::{LinkImportRecord, NewImportedLink};
use inkling_protocol::rpc::ImportLinksInput;
use inkling_protocol::{ImportedFrom, LastLinkImport, LinkImportReport, LinkImportUndo};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use serde_json::{Map, Value};
use std::collections::HashSet;

/// Every saved link's address, the Trash included: an import leaves those where they are.
async fn load_source_urls(db: &LibraryDb) -> Result<HashSet<String>, SyncError> {
    let rows = item::Entity::find().all(db.conn()).await?;
    let mut urls = HashSet::with_capacity(rows.len());
    for row in rows {
        if let Some(url) = row.source_url {
            urls.insert(url);
        }
    }
    Ok(urls)
}

/// Imports external links into the library, deduplicating identical normalized URLs
/// within the same batch as well as against already-saved items.
pub async fn import_links(
    db: &LibraryDb,
    input: ImportLinksInput,
) -> Result<LinkImportReport, SyncError> {
    let dry_run = input.dry_run.unwrap_or(false);
    let batch_id = new_id();
    let now = now_millis();
    let mut added = 0u64;
    let mut existing = 0u64;
    let mut rejected = 0u64;
    let mut seen_urls = HashSet::with_capacity(input.links.len());
    let existing_urls = if dry_run {
        load_source_urls(db).await?
    } else {
        HashSet::new()
    };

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

        let imported = ImportedFrom::new(
            &input.from,
            &batch_id,
            now,
            link.tags.as_deref().unwrap_or_default(),
            link.folder.as_deref().unwrap_or_default(),
            link.note.as_deref(),
        );
        let inserted = db
            .import_url(NewImportedLink {
                id: new_id(),
                url: normalized,
                title: link.title,
                saved_at: link
                    .saved_at
                    .filter(|saved| *saved > 0 && *saved <= now)
                    .unwrap_or(now),
                imported,
            })
            .await?;
        if inserted {
            added += 1;
        } else {
            existing += 1;
        }
    }

    let batch = (!dry_run && added > 0).then_some(batch_id);
    if let Some(batch) = &batch {
        db.record_link_import(&LinkImportRecord {
            batch: batch.clone(),
            from: input.from,
            at: now,
        })
        .await?;
    }

    Ok(LinkImportReport {
        batch,
        added,
        existing,
        rejected,
    })
}

/// What Undo of `batch` would take back (`removed`), and how many of its links it would
/// leave because they were renamed, written on, archived or filed since.
pub async fn link_import_undo_plan(
    db: &LibraryDb,
    batch: &str,
) -> Result<LinkImportUndo, SyncError> {
    let rows = item::Entity::find()
        .filter(item::Column::Metadata.contains("\"imported\""))
        .all(db.conn())
        .await?;
    let mut removed = Vec::new();
    let mut kept = 0u64;

    for row in rows {
        let meta: Map<String, Value> = serde_json::from_str(&row.metadata).unwrap_or_default();
        let Some(imported) = meta
            .get(ImportedFrom::KEY)
            .and_then(|value| serde_json::from_value::<ImportedFrom>(value.clone()).ok())
        else {
            continue;
        };
        if imported.batch != batch {
            continue;
        }
        let filed = db
            .item_spaces(&row.id)
            .await?
            .iter()
            .any(|space| imported.space.as_deref() != Some(space.as_str()));
        let changed = imported.edited || (!imported.tracked && row.updated_at > imported.at);
        if changed || filed || row.archived != 0 || !row.note.is_empty() {
            kept += 1;
        } else {
            removed.push(row.id);
        }
    }

    Ok(LinkImportUndo { removed, kept })
}

/// The import Undo would take back, or `None` once nothing of it is left to remove.
pub async fn last_link_import(db: &LibraryDb) -> Result<Option<LastLinkImport>, SyncError> {
    let Some(record) = db.last_link_import_record().await? else {
        return Ok(None);
    };
    let plan = link_import_undo_plan(db, &record.batch).await?;
    Ok((!plan.removed.is_empty()).then_some(LastLinkImport {
        batch: record.batch,
        from: record.from,
        imported_at: record.at,
        count: plan.removed.len() as u64,
        kept: plan.kept,
    }))
}

/// Removes untouched links from `batch`, preserving any item the user edited, archived, or filed.
pub async fn undo_link_import(db: &LibraryDb, batch: &str) -> Result<LinkImportUndo, SyncError> {
    let plan = link_import_undo_plan(db, batch).await?;
    for id in &plan.removed {
        db.delete_item(id).await?;
    }
    db.forget_link_import(batch).await?;
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_protocol::rpc::{CreateNoteInput, ImportedLink};
    use sea_orm::{ActiveModelTrait, Set};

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

    #[tokio::test]
    async fn undo_keeps_what_was_changed_after_an_import_made_by_the_old_app() {
        let db = LibraryDb::open_in_memory().await.expect("db");
        let report = import_links(
            &db,
            ImportLinksInput {
                from: "Pocket".to_owned(),
                dry_run: Some(false),
                links: vec![
                    link("https://example.com/as-it-arrived"),
                    link("https://example.com/renamed-there"),
                ],
            },
        )
        .await
        .expect("import");
        let batch = report.batch.expect("batch");
        // As the old app wrote them: no `tracked`, and an edit only moved `updated_at`.
        for row in item::Entity::find().all(db.conn()).await.expect("rows") {
            let renamed = row
                .source_url
                .as_deref()
                .is_some_and(|u| u.contains("renamed"));
            let at = row.updated_at;
            let mut meta: Map<String, Value> = serde_json::from_str(&row.metadata).expect("meta");
            let imported = meta
                .get_mut(ImportedFrom::KEY)
                .and_then(Value::as_object_mut)
                .expect("imported");
            imported.remove("tracked");
            imported.insert("at".to_owned(), at.into());
            let mut active: item::ActiveModel = row.into();
            active.metadata = Set(Value::Object(meta).to_string());
            active.updated_at = Set(if renamed { at + 1 } else { at });
            active.update(db.conn()).await.expect("update");
        }

        let undo = undo_link_import(&db, &batch).await.expect("undo");
        assert_eq!((undo.removed.len(), undo.kept), (1, 1));
    }
}
