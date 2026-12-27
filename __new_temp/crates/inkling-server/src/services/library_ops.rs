use crate::services::convert::db_err;
use crate::state::AppState;
use connectrpc::{ConnectError, ErrorCode};
use inkling_ocr::{NoopOcrEngine, OcrEngine};
use inkling_proto::dev::getinkling::v1 as pb;
use inkling_protocol::rpc::{ImportLinksInput, ImportedLink};
use std::path::Path;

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
    let links = req
        .links
        .into_iter()
        .map(|l| ImportedLink {
            url: l.url,
            title: l.title,
            saved_at: l.saved_at,
            tags: (!l.tags.is_empty()).then_some(l.tags),
            folder: (!l.folder.is_empty()).then_some(l.folder),
            note: l.note,
        })
        .collect();
    let report = inkling_sync::import_links(
        &state.db,
        ImportLinksInput {
            from: req.from,
            links,
            dry_run: Some(req.dry_run),
        },
    )
    .await
    .map_err(|e| ConnectError::new(ErrorCode::Internal, e.to_string()))?;
    Ok(pb::ImportLinksResponse {
        batch: report.batch.unwrap_or_default(),
        imported: report.added,
        skipped: report.existing,
        invalid: report.rejected,
        ..Default::default()
    })
}
