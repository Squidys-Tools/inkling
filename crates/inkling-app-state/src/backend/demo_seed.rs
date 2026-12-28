//! Curated editorial demo library seed spanning all 9 card kinds, regular & Smart Spaces,
//! a readable Markdown article, and Trash items.

use std::collections::HashMap;

use inkling_protocol::{
    CardMetadata, ItemKind, LibraryCard, Space, SpaceColor, SpaceKind, SpaceQuery,
};
use serde_json::json;

use crate::state::LibraryStore;

/// Creates a rich, curated editorial demo library spanning all 9 Inkling card kinds,
/// regular & Smart Spaces, a readable Markdown article, and Trash items.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn demo_library_store() -> LibraryStore {
    let base_ts: i64 = 1_765_000_000_000;
    let card = |id: &str,
                kind: ItemKind,
                title: &str,
                desc: &str,
                src_label: Option<&str>,
                src_url: Option<&str>,
                archived: bool,
                has_article: bool,
                meta: CardMetadata| LibraryCard {
        id: id.to_owned(),
        kind: kind.as_str().to_owned(),
        title: Some(title.to_owned()),
        description: Some(desc.to_owned()),
        source_url: src_url.map(ToOwned::to_owned),
        source_label: src_label.map(ToOwned::to_owned),
        local_asset_path: None,
        thumbnail_path: None,
        palette: None,
        ocr_text: String::new(),
        created_at: base_ts,
        updated_at: base_ts,
        archived,
        has_article_content: has_article,
        metadata: meta,
    };

    let cards = vec![
        card(
            "demo-article-1",
            ItemKind::Article,
            "Tools for Quiet Thought: Designing Software That Stays Out of the Way",
            "On warm surfaces, deliberate typography, and why personal knowledge libraries should feel like a well-lit studio table rather than a spreadsheet.",
            Some("ribbonfarm.com"),
            Some("https://example.org/tools-for-quiet-thought"),
            false,
            true,
            CardMetadata {
                reading_minutes: Some(json!(7)),
                author: Some(json!("Elena Vance")),
                ..CardMetadata::default()
            },
        ),
        card(
            "demo-quote-1",
            ItemKind::Quote,
            "Simplicity is about subtracting the obvious and adding the meaningful.",
            "John Maeda — The Laws of Simplicity",
            Some("The Laws of Simplicity"),
            Some("https://example.org/laws-of-simplicity"),
            false,
            false,
            CardMetadata::default(),
        ),
        card(
            "demo-note-1",
            ItemKind::Note,
            "Timber joinery notes & cedar finish tests",
            "Kanawa-tsugi splice holds remarkably well under tension; try tung oil + citrus solvent 1:1 on the bookshelf stiles before final assembly.",
            Some("Quick note"),
            None,
            false,
            false,
            CardMetadata::default(),
        ),
        card(
            "demo-book-1",
            ItemKind::Book,
            "The Elements of Typographic Style",
            "Robert Bringhurst · 4th Edition · Hartley & Marks",
            Some("EPUB · 398 pp"),
            None,
            false,
            false,
            CardMetadata {
                author: Some(json!("Robert Bringhurst")),
                ..CardMetadata::default()
            },
        ),
        card(
            "demo-image-1",
            ItemKind::Image,
            "Kyoto moss garden study at dusk",
            "Warm limestone path framed by Japanese maple shadows and raked gravel.",
            Some("4032 × 3024 · PNG"),
            None,
            false,
            false,
            CardMetadata {
                media_width: Some(json!(1600)),
                media_height: Some(json!(1200)),
                ..CardMetadata::default()
            },
        ),
        card(
            "demo-pdf-1",
            ItemKind::Pdf,
            "GPU-Accelerated Vector Rasterization with Analytic Anti-Aliasing",
            "SIGGRAPH technical paper on subpixel coverage, signed distance fields, and retained tile damage.",
            Some("PDF · 14 pages"),
            None,
            false,
            false,
            CardMetadata {
                pdf_page_count: Some(json!(14)),
                file_size_bytes: Some(json!(2_480_000)),
                ..CardMetadata::default()
            },
        ),
        card(
            "demo-video-1",
            ItemKind::Video,
            "Dieter Rams on Good Design & Longevity",
            "Archival interview covering the ten principles of industrial design and quiet restraint.",
            Some("vimeo.com · 18:42"),
            Some("https://vimeo.com/example"),
            false,
            false,
            CardMetadata {
                duration_seconds: Some(json!(1122)),
                ..CardMetadata::default()
            },
        ),
        card(
            "demo-post-1",
            ItemKind::Post,
            "@designcraft: The best desktop software respects muscle memory — real OS menus, instant keyboard navigation, and zero webview jank.",
            "Thread on native desktop ergonomics, frame pacing, and offline-first SQLite libraries.",
            Some("x.com"),
            Some("https://x.com/designcraft/status/1"),
            false,
            false,
            CardMetadata::default(),
        ),
        card(
            "demo-note-2",
            ItemKind::Note,
            "Weekend espresso dialing log",
            "18.5g washed Ethiopian · 93°C · 38g yield in 29s. Bright bergamot finish, slightly sweeter when ground one notch coarser.",
            Some("Quick note"),
            None,
            false,
            false,
            CardMetadata::default(),
        ),
        card(
            "demo-file-1",
            ItemKind::File,
            "studio-floorplan-v4.dxf",
            "Updated acoustic baffle dimensions and north window daylight measurements.",
            Some("DXF · 612 KB"),
            None,
            false,
            false,
            CardMetadata {
                file_size_bytes: Some(json!(626_688)),
                ..CardMetadata::default()
            },
        ),
        card(
            "demo-trash-1",
            ItemKind::Article,
            "Old conference travel itinerary (2025)",
            "Archived flight confirmation and hotel shuttle notes.",
            Some("travel.example.org"),
            Some("https://travel.example.org/2025"),
            true,
            false,
            CardMetadata::default(),
        ),
    ];

    let mut bodies = HashMap::new();
    bodies.insert(
        "demo-note-1".to_owned(),
        "# Timber joinery notes & cedar finish tests\n\nKanawa-tsugi splice holds remarkably well under tension when cut with a 0.2mm kerf.\n\n- Test tung oil + citrus solvent (1:1) on offcuts\n- Check grain runout on both stiles\n- Label mortise depth stops at 22mm".to_owned(),
    );
    bodies.insert(
        "demo-note-2".to_owned(),
        "18.5g washed Ethiopian, 93°C, 38g yield in 29 seconds.\n\nBright bergamot finish; backing off one click on the burrs opened up honeyed sweetness.".to_owned(),
    );
    bodies.insert(
        "demo-quote-1".to_owned(),
        "Simplicity is about subtracting the obvious and adding the meaningful.".to_owned(),
    );

    let mut articles = HashMap::new();
    articles.insert(
        "demo-article-1".to_owned(),
        "# Tools for Quiet Thought\n\nGood reference tools feel like a quiet studio table. You set down a book, clip a paragraph, sketch a margin note, and return weeks later to find everything exactly where your eye expects it.\n\n## Three Qualities of Calm Software\n\n1. **Immediate response** — every keystroke, scroll, and search query lands on the very next frame.\n2. **Warm legibility** — ink and paper tones that remain restful across hours of reading.\n3. **Local ownership** — your library lives in a single inspectable SQLite file on your machine.\n\n> “The details are not the details. They make the design.” — Charles Eames\n\n```rust\nlet lanes = compute_lane_count(width, 268.0, 14.0);\nlet layout = solve_masonry(&heights, width, lanes, 14.0);\n```\n".to_owned(),
    );

    let spaces = vec![
        Space {
            id: "space-design".to_owned(),
            name: "Design & Craft".to_owned(),
            color: SpaceColor::Orange,
            kind: SpaceKind::Regular,
            query: SpaceQuery::default(),
            position: 1,
            created_at: base_ts,
            updated_at: base_ts,
            item_count: Some(5),
        },
        Space {
            id: "space-reading".to_owned(),
            name: "Reading Room".to_owned(),
            color: SpaceColor::Blue,
            kind: SpaceKind::Smart,
            query: SpaceQuery {
                kind: Some(ItemKind::Article.as_str().to_owned()),
                ..SpaceQuery::default()
            },
            position: 2,
            created_at: base_ts,
            updated_at: base_ts,
            item_count: None,
        },
        Space {
            id: "space-notes".to_owned(),
            name: "Field Notes".to_owned(),
            color: SpaceColor::Green,
            kind: SpaceKind::Smart,
            query: SpaceQuery {
                kind: Some(ItemKind::Note.as_str().to_owned()),
                ..SpaceQuery::default()
            },
            position: 3,
            created_at: base_ts,
            updated_at: base_ts,
            item_count: None,
        },
        Space {
            id: "space-quotes".to_owned(),
            name: "Quotes".to_owned(),
            color: SpaceColor::Yellow,
            kind: SpaceKind::Smart,
            query: SpaceQuery {
                kind: Some(ItemKind::Quote.as_str().to_owned()),
                ..SpaceQuery::default()
            },
            position: 4,
            created_at: base_ts,
            updated_at: base_ts,
            item_count: None,
        },
    ];

    let mut space_members = HashMap::new();
    space_members.insert(
        "space-design".to_owned(),
        [
            "demo-article-1",
            "demo-quote-1",
            "demo-book-1",
            "demo-image-1",
            "demo-video-1",
        ]
        .into_iter()
        .map(ToOwned::to_owned)
        .collect(),
    );

    LibraryStore {
        cards,
        bodies,
        articles,
        spaces,
        space_members,
        ..LibraryStore::default()
    }
}
