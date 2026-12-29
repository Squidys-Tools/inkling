//! Atomic ingestion of `CaptureIntentV1` envelopes placed in `<library>/inbox/`.

use crate::SyncError;
use inkling_core::LibraryPaths;
use inkling_db::{DbError, LibraryDb};
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput};
use inkling_protocol::{
    CaptureIntentPayloadV1, CaptureIntentV1, cut_attribution, cut_quote, cut_title,
};
use std::fs;

const MAX_INBOX_FILE_BYTES: u64 = 2 * 1024 * 1024;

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
        // Only ordinary files of a sensible size: a link could point anywhere.
        let ordinary = fs::symlink_metadata(&path)
            .is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_INBOX_FILE_BYTES);
        if !ordinary {
            continue;
        }
        let Ok(raw) = fs::read(&path) else {
            continue;
        };
        let Ok(intent) = serde_json::from_slice::<CaptureIntentV1>(&raw) else {
            continue;
        };
        if intent.version != 1 {
            continue;
        }
        // A capture that can't be saved now stays for the next start and doesn't hold up others.
        let Ok(item_id) = save(db, intent).await else {
            continue;
        };
        fs::remove_file(&path)?;
        ids.push(item_id);
    }
    Ok(ids)
}

async fn save(db: &LibraryDb, intent: CaptureIntentV1) -> Result<String, DbError> {
    Ok(match intent.payload {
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
    })
}
