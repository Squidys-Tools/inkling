use crate::services::convert::db_err;
use crate::state::AppState;
use connectrpc::{ConnectError, ErrorCode};
use inkling_core::now_millis;
use inkling_ocr::{NoopOcrEngine, OcrEngine};
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_protocol::rpc::{ImportLinksInput, ImportedLink};
use serde_json::json;
use std::path::Path;

/// `app_settings` key storing JSON metadata for the most recent non-dry-run link import.
pub(crate) const LAST_LINK_IMPORT_SETTING: &str = "last_link_import";

pub(crate) fn compute_dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0_u64;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            total = total.saturating_add(compute_dir_size(&p));
        } else if let Ok(meta) = entry.metadata() {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

pub(crate) async fn run_item_ocr(state: &AppState, item_id: &str) -> Result<String, ConnectError> {
    let Some(item) = state.db.get_item(item_id).await.map_err(db_err)? else {
        return Err(ConnectError::new(ErrorCode::NotFound, "item not found"));
    };
    let Some(rel) = item.detail.local_asset_path else {
        return Ok(String::new());
    };
    let resolved = state
        .paths
        .resolve_existing_asset(&rel)
        .map_err(|e| ConnectError::new(ErrorCode::NotFound, e.to_string()))?;
    let bytes = tokio::fs::read(&resolved)
        .await
        .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
    NoopOcrEngine
        .recognize(&bytes)
        .await
        .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))
}

pub(crate) async fn handle_import_links(
    state: &AppState,
    req: pb::ImportLinksRequest,
) -> Result<pb::ImportLinksResponse, ConnectError> {
    let dry_run = req.dry_run;
    let source = (!dry_run).then(|| req.from.clone());
    let mut links = Vec::with_capacity(req.links.len());
    for link in req.links {
        links.push(ImportedLink {
            url: link.url,
            title: link.title,
            saved_at: link.saved_at,
            tags: (!link.tags.is_empty()).then_some(link.tags),
            folder: (!link.folder.is_empty()).then_some(link.folder),
            note: link.note,
        });
    }
    let report = inkling_sync::import_links(
        &state.db,
        ImportLinksInput {
            from: req.from,
            links,
            dry_run: Some(dry_run),
        },
    )
    .await
    .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;

    let batch = report.batch.unwrap_or_default();
    if let Some(source) = source {
        let meta = json!({
            "batch": batch,
            "from": source,
            "importedAt": now_millis(),
            "imported": report.added,
            "skipped": report.existing,
            "invalid": report.rejected,
        });
        state
            .db
            .set_setting(LAST_LINK_IMPORT_SETTING, &meta.to_string())
            .await
            .map_err(db_err)?;
    }

    Ok(pb::ImportLinksResponse {
        batch,
        imported: report.added,
        skipped: report.existing,
        invalid: report.rejected,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_core::LibraryPaths;
    use inkling_db::LibraryDb;
    use serde_json::Value;
    use tempfile::tempdir;

    #[tokio::test]
    async fn import_links_persists_last_link_import_only_on_non_dry_run() {
        let dir = tempdir().expect("tempdir");
        let paths = LibraryPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");
        let db = LibraryDb::open_in_memory().await.expect("db");
        let state = AppState::new(db, paths);

        // Dry run must NOT persist last_link_import.
        let dry_resp = handle_import_links(
            &state,
            pb::ImportLinksRequest {
                from: "pocket".to_owned(),
                links: vec![pb::ImportedLinkEntry {
                    url: "https://rust-lang.org".to_owned(),
                    title: Some("Rust".to_owned()),
                    ..Default::default()
                }],
                dry_run: true,
                ..Default::default()
            },
        )
        .await
        .expect("dry run");
        assert_eq!(dry_resp.imported, 1);
        assert!(
            state
                .db
                .get_setting(LAST_LINK_IMPORT_SETTING)
                .await
                .expect("setting")
                .is_none()
        );

        // Real import persists batch id, source, timestamp, and counts.
        let live_resp = handle_import_links(
            &state,
            pb::ImportLinksRequest {
                from: "pocket".to_owned(),
                links: vec![
                    pb::ImportedLinkEntry {
                        url: "https://rust-lang.org".to_owned(),
                        title: Some("Rust".to_owned()),
                        ..Default::default()
                    },
                    pb::ImportedLinkEntry {
                        url: "javascript:alert(1)".to_owned(),
                        title: Some("Bad".to_owned()),
                        ..Default::default()
                    },
                ],
                dry_run: false,
                ..Default::default()
            },
        )
        .await
        .expect("live import");
        assert_ne!(live_resp.batch, "");
        assert_eq!(live_resp.imported, 1);
        assert_eq!(live_resp.invalid, 1);

        let stored = state
            .db
            .get_setting(LAST_LINK_IMPORT_SETTING)
            .await
            .expect("get setting")
            .expect("persisted");
        let parsed: Value = serde_json::from_str(&stored).expect("json");
        assert_eq!(parsed["batch"], live_resp.batch);
        assert_eq!(parsed["from"], "pocket");
        assert_eq!(parsed["imported"], 1);
        assert_eq!(parsed["skipped"], 0);
        assert_eq!(parsed["invalid"], 1);
        assert!(parsed["importedAt"].as_i64().unwrap_or(0) > 0);
    }
}
