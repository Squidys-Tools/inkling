//! Keeps every item's text vector current, for search by meaning, and every picture's
//! image vector, for finding pictures that look alike.
//!
//! The indexer asks the database which items need a vector instead of being told,
//! so a capture, edit, import or model change can't be missed.

use crate::handlers::JobContext;
use inkling_ai::{AiError, ImageEmbedder, PICTURE_EDGE};
use inkling_protocol::{ImportedFrom, ItemRecord, SimilarityBy};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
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
    pictures: Option<Arc<dyn ImageEmbedder>>,
    /// Pictures that could not be read.
    unseen: HashSet<String>,
    /// When to try the picture model again after it could not be had, and how long to
    /// wait the time after that. Kept apart from the text retry, so a missing picture
    /// model never holds back search.
    look_after: Option<Instant>,
    look_wait: Duration,
}

impl Indexer {
    #[must_use]
    pub fn new(ctx: Arc<JobContext>) -> Self {
        Self {
            ctx,
            failed: HashMap::new(),
            pictures: None,
            unseen: HashSet::new(),
            look_after: None,
            look_wait: FIRST_RETRY,
        }
    }

    /// Also looks at pictures with `model`, once every item's words are done.
    #[must_use]
    pub fn with_pictures(mut self, model: Arc<dyn ImageEmbedder>) -> Self {
        self.pictures = Some(model);
        self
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
            Ok(None) => return self.look_step().await,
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

    /// Looks at the newest picture that has no vector, fetching the model first if it is
    /// missing.
    async fn look_step(&mut self) -> IndexStep {
        let Some(model) = self.pictures.clone() else {
            return IndexStep::Idle;
        };
        if self.look_after.is_some_and(|after| Instant::now() < after) {
            return IndexStep::Idle;
        }
        let limit = u32::try_from(self.unseen.len())
            .unwrap_or(u32::MAX - 1)
            .saturating_add(1);
        let Ok(waiting) = self
            .ctx
            .db
            .pictures_awaiting_embedding(model.model_id(), limit)
            .await
        else {
            return IndexStep::Unavailable;
        };
        let Some((id, version)) = waiting
            .into_iter()
            .find(|(id, _)| !self.unseen.contains(id))
        else {
            return IndexStep::Idle;
        };
        if !model.is_ready()
            && let Err(error) = model.prepare().await
        {
            tracing::warn!(%error, "picture model is not available yet");
            return self.look_later();
        }
        match self.look_at(&model, &id).await {
            Ok(vector) => {
                if let Err(error) = self
                    .ctx
                    .db
                    .upsert_embedding_at(
                        &id,
                        SimilarityBy::Image,
                        model.model_id(),
                        &vector,
                        version,
                    )
                    .await
                {
                    tracing::warn!(item_id = %id, %error, "picture vector could not be stored");
                    self.unseen.insert(id);
                }
            }
            Err(LookError::Model(error)) => {
                tracing::warn!(%error, "picture model could not be loaded");
                return self.look_later();
            }
            Err(LookError::Picture(error)) => {
                tracing::debug!(item_id = %id, %error, "picture could not be looked at");
                self.unseen.insert(id);
            }
        }
        self.look_wait = FIRST_RETRY;
        IndexStep::Indexed
    }

    fn look_later(&mut self) -> IndexStep {
        self.look_after = Some(Instant::now() + self.look_wait);
        self.look_wait = self.look_wait.saturating_mul(2).min(LAST_RETRY);
        IndexStep::Idle
    }

    async fn look_at(
        &self,
        model: &Arc<dyn ImageEmbedder>,
        id: &str,
    ) -> Result<Vec<f32>, LookError> {
        let unread = |error: &dyn std::fmt::Display| LookError::Picture(error.to_string());
        let item = self.ctx.db.get_item(id).await.map_err(|e| unread(&e))?;
        let asset = item
            .and_then(|item| item.detail.local_asset_path)
            .ok_or_else(|| LookError::Picture("it has no file".to_owned()))?;
        let path = self
            .ctx
            .paths
            .resolve_existing_asset(&asset)
            .map_err(|e| unread(&e))?;
        let bytes = tokio::fs::read(path).await.map_err(|e| unread(&e))?;
        let model = Arc::clone(model);
        tokio::task::spawn_blocking(move || {
            let square = inkling_media::center_square(&bytes, PICTURE_EDGE)
                .map_err(|e| LookError::Picture(e.to_string()))?;
            model.embed_picture(&square).map_err(|error| match error {
                AiError::ModelUnavailable(_) => LookError::Model(error),
                _ => LookError::Picture(error.to_string()),
            })
        })
        .await
        .map_err(|e| unread(&e))?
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
                            if let Some(pictures) = &self.pictures {
                                pictures.release();
                            }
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

enum LookError {
    /// The model is missing or damaged, so no picture can be looked at yet.
    Model(AiError),
    /// This one picture cannot be read.
    Picture(String),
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
    use crate::files::{NewFile, save_file};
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

    /// Says a picture's vector is its share of red and blue.
    #[derive(Debug)]
    struct Colours;

    impl ImageEmbedder for Colours {
        fn model_id(&self) -> &'static str {
            "colours-test"
        }

        fn embed_picture(&self, rgb: &[u8]) -> Result<Vec<f32>, AiError> {
            Ok(vec![f32::from(rgb[0]) + 1.0, f32::from(rgb[2]) + 1.0])
        }
    }

    #[tokio::test]
    async fn pictures_are_looked_at_once_and_found_alike() {
        let dir = tempdir().expect("tempdir");
        let paths = Arc::new(LibraryPaths::new(dir.path()));
        paths.ensure_dirs().expect("dirs");
        let db = Arc::new(LibraryDb::open_in_memory().await.expect("db"));
        let mut indexer = Indexer::new(Arc::new(JobContext {
            db: Arc::clone(&db),
            paths: Arc::clone(&paths),
            embedder: Arc::new(HashingEmbedder::default()),
            ocr: Arc::new(inkling_ocr::PaddleEngine::new(dir.path())),
            fetch_options: FetchOptions::default(),
        }))
        .with_pictures(Arc::new(Colours));

        let mut ids = Vec::new();
        for (name, colour) in [
            ("a.png", [250, 0, 0]),
            ("b.png", [200, 0, 20]),
            ("c.png", [0, 0, 250]),
        ] {
            let mut png = std::io::Cursor::new(Vec::new());
            image::RgbImage::from_pixel(8, 8, image::Rgb(colour))
                .write_to(&mut png, image::ImageFormat::Png)
                .expect("png");
            let saved = save_file(
                &db,
                &paths,
                NewFile {
                    name,
                    bytes: png.get_ref(),
                    ..Default::default()
                },
            )
            .await
            .expect("save");
            ids.push(saved.detail.id);
        }
        // Each has a title to index, then its pixels.
        assert_eq!(drain(&mut indexer).await, 6);

        let like = db
            .similar_items(&ids[0], SimilarityBy::Image, 2)
            .await
            .expect("similar");
        let like: Vec<&String> = like.iter().map(|card| &card.id).collect();
        assert_eq!(like, [&ids[1], &ids[2]]);
    }

    /// A picture model that cannot be had.
    #[derive(Debug)]
    struct Missing;

    impl ImageEmbedder for Missing {
        fn model_id(&self) -> &'static str {
            "missing-test"
        }

        fn embed_picture(&self, _: &[u8]) -> Result<Vec<f32>, AiError> {
            Err(AiError::ModelUnavailable("offline".to_owned()))
        }
    }

    #[tokio::test]
    async fn a_missing_picture_model_does_not_hold_back_words() {
        let dir = tempdir().expect("tempdir");
        let paths = Arc::new(LibraryPaths::new(dir.path()));
        paths.ensure_dirs().expect("dirs");
        let db = Arc::new(LibraryDb::open_in_memory().await.expect("db"));
        let mut indexer = Indexer::new(Arc::new(JobContext {
            db: Arc::clone(&db),
            paths: Arc::clone(&paths),
            embedder: Arc::new(HashingEmbedder::default()),
            ocr: Arc::new(inkling_ocr::PaddleEngine::new(dir.path())),
            fetch_options: FetchOptions::default(),
        }))
        .with_pictures(Arc::new(Missing));
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(8, 8, image::Rgb([9, 9, 9]))
            .write_to(&mut png, image::ImageFormat::Png)
            .expect("png");
        save_file(
            &db,
            &paths,
            NewFile {
                name: "a.png",
                bytes: png.get_ref(),
                ..Default::default()
            },
        )
        .await
        .expect("save");

        assert_eq!(drain(&mut indexer).await, 1);
        db.create_note(CreateNoteInput {
            title: None,
            body: "written while offline".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .expect("note");
        assert_eq!(drain(&mut indexer).await, 1);
    }
}
