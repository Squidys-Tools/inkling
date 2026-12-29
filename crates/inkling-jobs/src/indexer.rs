//! Keeps every item's text vector current, for search by meaning.
//!
//! The indexer asks the database which items need a vector instead of being told,
//! so a capture, edit, import or model change can't be missed.

use crate::handlers::JobContext;
use inkling_ai::AiError;
use inkling_protocol::{ImportedFrom, ItemRecord, SimilarityBy};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;

const POLL: Duration = Duration::from_secs(3);
const FIRST_RETRY: Duration = Duration::from_secs(30);
const LAST_RETRY: Duration = Duration::from_secs(300);

/// What one [`Indexer::step`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexStep {
    /// Handled one item; there may be more.
    Indexed,
    /// Every item is current.
    Idle,
    /// The model could not be fetched or loaded; try again later.
    Unavailable,
}

#[derive(Debug)]
pub struct Indexer {
    ctx: Arc<JobContext>,
    /// Items the model could not read, by the version it failed on.
    failed: HashMap<String, i64>,
}

impl Indexer {
    #[must_use]
    pub fn new(ctx: Arc<JobContext>) -> Self {
        Self {
            ctx,
            failed: HashMap::new(),
        }
    }

    async fn next_pending_item(&self, model_id: &str) -> Result<Option<(String, i64)>, ()> {
        let limit = u32::try_from(self.failed.len())
            .unwrap_or(u32::MAX - 1)
            .saturating_add(1);
        let waiting = self
            .ctx
            .db
            .items_awaiting_embedding(model_id, limit)
            .await
            .map_err(|_| ())?;
        Ok(waiting
            .into_iter()
            .find(|(id, version)| self.failed.get(id) != Some(version)))
    }

    async fn embed_item_text(
        embedder: &Arc<dyn inkling_ai::Embedder>,
        id: &str,
        item: &ItemRecord,
    ) -> Result<Vec<f32>, IndexStep> {
        let Some(text) = embedding_input(item) else {
            return Ok(Vec::new());
        };
        let model = Arc::clone(embedder);
        match tokio::task::spawn_blocking(move || model.embed(&text)).await {
            Ok(Ok(vector)) => Ok(vector),
            Ok(Err(error @ AiError::ModelUnavailable(_))) => {
                tracing::warn!(%error, "search model could not be loaded");
                Err(IndexStep::Unavailable)
            }
            outcome => {
                tracing::warn!(item_id = %id, ?outcome, "item could not be indexed");
                Err(IndexStep::Indexed)
            }
        }
    }

    /// Embeds the newest item that needs it, fetching the model first if it is missing.
    pub async fn step(&mut self) -> IndexStep {
        let embedder = Arc::clone(&self.ctx.embedder);
        let (id, version) = match self.next_pending_item(embedder.model_id()).await {
            Ok(Some(candidate)) => candidate,
            Ok(None) => return IndexStep::Idle,
            Err(()) => return IndexStep::Unavailable,
        };
        if !embedder.is_ready()
            && let Err(error) = embedder.prepare().await
        {
            tracing::warn!(%error, "search model is not available yet");
            return IndexStep::Unavailable;
        }
        let Ok(Some(item)) = self.ctx.db.get_item(&id).await else {
            self.failed.insert(id, version);
            return IndexStep::Indexed;
        };

        let vector = match Self::embed_item_text(&embedder, &id, &item).await {
            Ok(vector) => vector,
            Err(step) => {
                if step == IndexStep::Indexed {
                    self.failed.insert(id, version);
                }
                return step;
            }
        };
        if let Err(error) = self
            .ctx
            .db
            .upsert_embedding_at(
                &id,
                SimilarityBy::Text,
                embedder.model_id(),
                &vector,
                version,
            )
            .await
        {
            tracing::warn!(item_id = %id, %error, "item vector could not be stored");
            self.failed.insert(id, version);
        }
        IndexStep::Indexed
    }

    /// Runs until `shutdown` signals `true`.
    pub fn spawn(mut self, mut shutdown: watch::Receiver<bool>) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let work = async {
                // So the first search does not wait for the model to load.
                if self.ctx.embedder.is_ready() {
                    let model = Arc::clone(&self.ctx.embedder);
                    let _ = tokio::task::spawn_blocking(move || model.embed_query("warm up")).await;
                }
                let mut retry = FIRST_RETRY;
                loop {
                    match self.step().await {
                        IndexStep::Indexed => retry = FIRST_RETRY,
                        IndexStep::Idle => {
                            self.ctx.embedder.release();
                            tokio::time::sleep(POLL).await;
                        }
                        IndexStep::Unavailable => {
                            tokio::time::sleep(retry).await;
                            retry = retry.saturating_mul(2).min(LAST_RETRY);
                        }
                    }
                }
            };
            tokio::select! {
                () = work => {}
                _ = shutdown.wait_for(|stop| *stop) => {}
            }
        })
    }
}

/// The words that describe an item, which is what its vector stands for.
fn embedding_input(item: &ItemRecord) -> Option<String> {
    let detail = &item.detail;
    let body = if detail.body.trim().is_empty() {
        detail.description.as_deref().unwrap_or_default()
    } else {
        &detail.body
    };
    // A link's tags, folder and note from the app it was imported from.
    let imported: ImportedFrom = detail
        .metadata
        .get(ImportedFrom::KEY)
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .unwrap_or_default();
    let tags = imported.tags.join(", ");
    let folder = imported.folder.join(" / ");
    let parts: Vec<&str> = [
        detail.title.as_deref().unwrap_or_default(),
        &detail.note,
        body,
        &detail.ocr_text,
        &tags,
        &folder,
        imported.note.as_deref().unwrap_or_default(),
    ]
    .into_iter()
    .map(str::trim)
    .filter(|part| !part.is_empty())
    .collect();
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkling_ai::{Embedder, HashingEmbedder};
    use inkling_core::LibraryPaths;
    use inkling_db::LibraryDb;
    use inkling_fetch::FetchOptions;
    use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, UpdateItemInput};
    use tempfile::tempdir;

    async fn drain(indexer: &mut Indexer) -> usize {
        let mut count = 0;
        while indexer.step().await == IndexStep::Indexed {
            count += 1;
            assert!(count < 20, "the indexer keeps picking the same items");
        }
        count
    }

    #[tokio::test]
    async fn every_written_item_is_indexed_and_again_after_it_changes() {
        let dir = tempdir().expect("tempdir");
        let db = Arc::new(LibraryDb::open_in_memory().await.expect("db"));
        let embedder = HashingEmbedder::default();
        let mut indexer = Indexer::new(Arc::new(JobContext {
            db: Arc::clone(&db),
            paths: Arc::new(LibraryPaths::new(dir.path())),
            embedder: Arc::new(embedder.clone()),
            ocr: Arc::new(inkling_ocr::PaddleEngine::new(dir.path())),
            fetch_options: FetchOptions::default(),
        }));

        // Nothing here queues a job: a note and a bare link are enough.
        let note = db
            .create_note(CreateNoteInput {
                title: Some("Kiln log".to_owned()),
                body: "Stoneware firing schedule".to_owned(),
                metadata: None,
                sample: None,
            })
            .await
            .expect("note");
        db.capture_url(CaptureUrlInput {
            source_url: "https://example.com/".to_owned(),
            capture_source: None,
            title: None,
        })
        .await
        .expect("link");
        assert_eq!(drain(&mut indexer).await, 2);

        tokio::time::sleep(Duration::from_millis(5)).await;
        db.update_item(UpdateItemInput {
            id: note.detail.id.clone(),
            body: Some("Sourdough starter".to_owned()),
            title: None,
            description: None,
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
        .expect("edit");
        assert_eq!(drain(&mut indexer).await, 1);

        let query = embedder.embed("sourdough starter").expect("query");
        let hits = db
            .search_by_vector(&query, SimilarityBy::Text, embedder.model_id(), 0.0, 5)
            .await
            .expect("search");
        assert_eq!(hits.first().map(|card| &card.id), Some(&note.detail.id));
    }
}
