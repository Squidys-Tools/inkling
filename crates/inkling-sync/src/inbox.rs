//! Atomic ingestion of `CaptureIntentV1` envelopes placed in `<library>/inbox/`.

use crate::SyncError;
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput};
use inkling_protocol::{
    CaptureIntentPayloadV1, CaptureIntentV1, cut_attribution, cut_quote, cut_title,
};
use std::fs;

/// Drains valid `.json` capture intent envelopes from `<library>/inbox/`, removing each
/// file once durably stored in SQLite. Returns the IDs of created/matched items.
pub async fn drain_inbox(db: &LibraryDb, paths: &LibraryPaths) -> Result<Vec<String>, SyncError> {
    let inbox = paths.inbox_dir();
    if !inbox.exists() {
        return Ok(Vec::new());
    }
    let mut ids = Vec::new();
    for entry in fs::read_dir(&inbox)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let raw = fs::read(&path)?;
        let Ok(intent) = serde_json::from_slice::<CaptureIntentV1>(&raw) else {
            continue;
        };
        if intent.version != 1 {
            continue;
        }
        let item_id = match intent.payload {
            CaptureIntentPayloadV1::Page(p) => {
                db.capture_url(CaptureUrlInput {
                    source_url: p.url,
                    capture_source: Some(intent.source),
                    title: Some(cut_title(&p.title)),
                })
                .await?
                .detail
                .id
            }
            CaptureIntentPayloadV1::Quote(q) => {
                db.create_quote(CreateQuoteInput {
                    body: cut_quote(&q.selection),
                    attribution: Some(cut_attribution(&q.attribution)),
                    source_url: Some(q.url),
                    metadata: None,
                    sample: None,
                })
                .await?
                .detail
                .id
            }
            CaptureIntentPayloadV1::Image(img) => {
                db.capture_url(CaptureUrlInput {
                    source_url: img.image_url,
                    capture_source: Some(intent.source),
                    title: Some(cut_title(&img.alt)),
                })
                .await?
                .detail
                .id
            }
            CaptureIntentPayloadV1::Note(n) => {
                db.create_note(CreateNoteInput {
                    title: None,
                    body: n.text,
                    metadata: None,
                    sample: None,
                })
                .await?
                .detail
                .id
            }
        };
        fs::remove_file(&path)?;
        ids.push(item_id);
    }
    Ok(ids)
}
