//! Isolated SQLite library fixtures (`empty`, `demo`, `stress`, `fault`) backed by real `inkling-db`.

use inkling_app::backend::{
    apply_saved_preferences, arc_sqlite_sink, demo_library_store, snapshot_from_db,
};
use inkling_app::state::InklingApp;
use inkling_core::LibraryPaths;
use inkling_db::LibraryDb;
use inkling_protocol::rpc::{CaptureUrlInput, CreateNoteInput, CreateQuoteInput, CreateSpaceInput};
use inkling_protocol::{ItemKind, SpaceColor};
use tempfile::TempDir;

/// Standard deterministic QA fixture profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixtureKind {
    /// Clean empty SQLite library (first-run state).
    Empty,
    /// Curated multi-kind editorial demo library persisted into real SQLite.
    Demo,
    /// High-volume stress library (180 cards across 6 Spaces) for layout/virtualization audits.
    Stress,
    /// Error-injected state to verify graceful error banners and Blot sad expression.
    Fault,
}

impl FixtureKind {
    /// Parses a CLI/MCP fixture name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "empty" => Some(Self::Empty),
            "demo" => Some(Self::Demo),
            "stress" => Some(Self::Stress),
            "fault" => Some(Self::Fault),
            _ => None,
        }
    }
}

/// Self-cleaning temporary SQLite library + [`LibraryDb`] for isolated E2E QA runs.
pub struct QaWorkspace {
    _dir: TempDir,
    pub db: LibraryDb,
    pub kind: FixtureKind,
}

impl std::fmt::Debug for QaWorkspace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QaWorkspace")
            .field("kind", &self.kind)
            .field("db_path", &self.db.path())
            .finish_non_exhaustive()
    }
}

impl QaWorkspace {
    /// Provisions an isolated temp directory, opens SQLite via `LibraryDb`, runs migrations,
    /// and seeds the requested [`FixtureKind`].
    pub async fn create(kind: FixtureKind) -> Result<Self, String> {
        let dir = TempDir::new().map_err(|e| format!("tempdir: {e}"))?;
        let paths = LibraryPaths::new(dir.path());
        paths.ensure_dirs().map_err(|e| format!("paths: {e}"))?;
        let db = LibraryDb::open(paths.database())
            .await
            .map_err(|e| format!("db open: {e}"))?;

        match kind {
            FixtureKind::Empty => {}
            FixtureKind::Demo | FixtureKind::Fault => {
                seed_demo_into_db(&db).await?;
            }
            FixtureKind::Stress => {
                seed_stress_into_db(&db, 180).await?;
            }
        }

        Ok(Self {
            _dir: dir,
            db,
            kind,
        })
    }

    /// Loads a fresh [`InklingApp`] from this workspace's SQLite database and attaches a live
    /// [`inkling_app::backend::SqlitePersistenceSink`] so UI mutations write through to SQLite.
    pub async fn load_app(&self, rt_handle: tokio::runtime::Handle) -> Result<InklingApp, String> {
        // The app state is large, so this future is kept on the heap rather than in each caller's.
        Box::pin(async move {
            let mut app = InklingApp::new_empty();
            app.library = snapshot_from_db(&self.db).await?;
            apply_saved_preferences(&self.db, &mut app.settings, &mut app.library).await;
            if self.kind == FixtureKind::Demo || self.kind == FixtureKind::Fault {
                // Attach rich editorial markdown article body for the seeded article card.
                let demo = demo_library_store();
                if let Some(first_article) = app
                    .library
                    .cards
                    .iter()
                    .find(|c| {
                        ItemKind::parse_or_default(&c.kind) == ItemKind::Article && !c.archived
                    })
                    .map(|c| c.id.clone())
                    && let Some(md) = demo.articles.get("demo-article-1")
                {
                    app.library.articles.insert(first_article, md.clone());
                }
            }
            if self.kind == FixtureKind::Fault {
                app.library.error_banner =
                    Some("Background capture service unavailable (simulated QA fault).".to_owned());
                app.sync_mascot_mood();
            }
            app.set_persistence(arc_sqlite_sink(self.db.clone(), &rt_handle));
            Ok(app)
        })
        .await
    }
}

async fn seed_demo_into_db(db: &LibraryDb) -> Result<(), String> {
    let demo = demo_library_store();
    let mut id_map = std::collections::HashMap::new();

    for card in &demo.cards {
        let kind = ItemKind::parse_or_default(&card.kind);
        let body = demo
            .bodies
            .get(&card.id)
            .cloned()
            .or_else(|| card.description.clone())
            .unwrap_or_default();

        let created = match kind {
            ItemKind::Quote => db
                .create_quote(CreateQuoteInput {
                    body: card.title.clone().unwrap_or(body),
                    attribution: card.description.clone(),
                    source_url: card.source_url.clone(),
                    metadata: None,
                    sample: None,
                })
                .await
                .map_err(|e| format!("seed quote {}: {e}", card.id))?,
            ItemKind::Article | ItemKind::Video | ItemKind::Post if card.source_url.is_some() => db
                .capture_url(CaptureUrlInput {
                    source_url: card.source_url.clone().unwrap_or_default(),
                    capture_source: Some("seed".to_owned()),
                    title: card.title.clone(),
                })
                .await
                .map_err(|e| format!("seed url {}: {e}", card.id))?,
            _ => db
                .create_note(CreateNoteInput {
                    title: card.title.clone(),
                    body: if body.trim().is_empty() {
                        card.title.clone().unwrap_or_else(|| "Item".to_owned())
                    } else {
                        body
                    },
                    metadata: None,
                    sample: None,
                })
                .await
                .map_err(|e| format!("seed note {}: {e}", card.id))?,
        };
        if card.archived {
            db.set_archived(&created.detail.id, true)
                .await
                .map_err(|e| format!("archive {}: {e}", card.id))?;
        }
        id_map.insert(card.id.clone(), created.detail.id);
    }

    let mut space_map = std::collections::HashMap::new();
    for space in &demo.spaces {
        let created = db
            .create_space(CreateSpaceInput {
                name: space.name.clone(),
                color: Some(space.color),
            })
            .await
            .map_err(|e| format!("create demo space {}: {e}", space.name))?;
        space_map.insert(space.id.clone(), created.id);
    }
    for (orig_sid, orig_items) in &demo.space_members {
        if let Some(real_sid) = space_map.get(orig_sid) {
            for orig_iid in orig_items {
                if let Some(real_iid) = id_map.get(orig_iid) {
                    db.add_to_space(real_sid, real_iid)
                        .await
                        .map_err(|e| format!("add_to_space: {e}"))?;
                }
            }
        }
    }
    Ok(())
}

async fn seed_stress_into_db(db: &LibraryDb, count: usize) -> Result<(), String> {
    let mut notes = Vec::with_capacity(count);
    for i in 0..count {
        let note = db.create_note(CreateNoteInput {
            title: Some(format!("Stress Library Entry #{i:04}")),
            body: format!(
                "Deterministic stress fixture item {i} testing multi-column shortest-lane masonry stability and search token zebra{i}."
            ),
            metadata: None,
            sample: None,
        })
        .await
        .map_err(|e| format!("insert stress item {i}: {e}"))?;
        notes.push(note.detail.id);
    }
    for (idx, color) in SpaceColor::ALL.into_iter().enumerate() {
        let space = db
            .create_space(CreateSpaceInput {
                name: format!("Collection {}", idx + 1),
                color: Some(color),
            })
            .await
            .map_err(|e| format!("create stress space {idx}: {e}"))?;
        for note in &notes {
            db.add_to_space(&space.id, note)
                .await
                .map_err(|e| format!("fill stress space {idx}: {e}"))?;
        }
    }
    Ok(())
}
