//! Curated editorial demo library seed spanning all 9 card kinds, regular & Smart Spaces,
//! a readable Markdown article with an inline picture, a multi-page sample PDF, color palettes,
//! a rich X post, a book with its own cover, and a note with tickable to-dos.

use std::collections::HashMap;

use inkling_protocol::{
    CardMetadata, ItemKind, LibraryCard, Space, SpaceColor, SpaceKind, SpaceQuery,
};
use serde_json::json;

use crate::state::LibraryStore;

const DEMO_BASE_TS: i64 = 1_765_000_000_000;

/// Creates a rich, curated editorial demo library spanning all 9 Inkling card kinds.
///
/// Includes regular and Smart Spaces, a readable Markdown article with an inline illustration,
/// a real 3-page sample PDF, image color palettes, a rich X post, a covered book, a note with
/// tickable to-dos, and Trash items.
#[must_use]
pub fn demo_library_store() -> LibraryStore {
    let cards = demo_cards();
    let (bodies, articles) = demo_bodies_and_articles();
    let (spaces, space_members) = demo_spaces_and_members();

    LibraryStore {
        cards,
        bodies,
        articles,
        spaces,
        space_members,
        ..LibraryStore::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn make_demo_card(
    id: &str,
    kind: ItemKind,
    title: &str,
    desc: &str,
    src_label: Option<&str>,
    src_url: Option<&str>,
    archived: bool,
    has_article: bool,
    meta: CardMetadata,
) -> LibraryCard {
    make_demo_card_with_picture(
        id,
        kind,
        title,
        desc,
        src_label,
        src_url,
        None,
        None,
        archived,
        has_article,
        meta,
    )
}

#[allow(clippy::too_many_arguments)]
fn make_demo_card_with_picture(
    id: &str,
    kind: ItemKind,
    title: &str,
    desc: &str,
    src_label: Option<&str>,
    src_url: Option<&str>,
    sample_picture: Option<&str>,
    palette: Option<&[&str]>,
    archived: bool,
    has_article: bool,
    meta: CardMetadata,
) -> LibraryCard {
    LibraryCard {
        id: id.to_owned(),
        kind: kind.as_str().to_owned(),
        title: Some(title.to_owned()),
        description: Some(desc.to_owned()),
        source_url: src_url.map(ToOwned::to_owned),
        source_label: src_label.map(ToOwned::to_owned),
        local_asset_path: sample_picture.map(ToOwned::to_owned),
        thumbnail_path: sample_picture.map(ToOwned::to_owned),
        palette: palette.map(|colors| colors.iter().map(|hex| (*hex).to_owned()).collect()),
        ocr_text: String::new(),
        created_at: DEMO_BASE_TS,
        updated_at: DEMO_BASE_TS,
        archived,
        has_article_content: has_article,
        metadata: meta,
    }
}

fn demo_cards() -> Vec<LibraryCard> {
    let mut cards = demo_reading_cards();
    cards.extend(demo_collection_cards());
    cards.extend(demo_media_and_misc_cards());
    cards
}

fn demo_reading_cards() -> Vec<LibraryCard> {
    let mut kiyomizu = make_demo_card_with_picture(
        "demo-image-1",
        ItemKind::Image,
        "Kiyomizu-dera wooden hall, Kyoto",
        "Hand-tinted albumen print looking down the timber veranda at Kiyomizu-dera in Kyoto.",
        Some("Archival print · WEBP"),
        None,
        Some("samples/kiyomizu.webp"),
        Some(&["#6c5647", "#806c5b", "#99816b", "#483327", "#523b2f"]),
        false,
        false,
        CardMetadata {
            media_width: Some(json!(1440)),
            media_height: Some(json!(1128)),
            ..CardMetadata::default()
        },
    );
    "KIYOMIZU AT KIOTO.".clone_into(&mut kiyomizu.ocr_text);

    vec![
        make_demo_card(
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
        kiyomizu,
        make_demo_card(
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
        make_demo_card_with_picture(
            "demo-image-2",
            ItemKind::Image,
            "Arashiyama cherry blossoms, Kyoto",
            "Utagawa Hiroshige woodblock print of rafts drifting past flowering hills in Kyoto.",
            Some("Woodblock print · WEBP"),
            None,
            Some("samples/arashiyama.webp"),
            Some(&["#5f767c", "#b6a691", "#d6c9b3", "#3e505a", "#5f5753"]),
            false,
            false,
            CardMetadata {
                media_width: Some(json!(1440)),
                media_height: Some(json!(936)),
                ..CardMetadata::default()
            },
        ),
    ]
}

fn demo_collection_cards() -> Vec<LibraryCard> {
    vec![
        make_demo_card(
            "demo-note-1",
            ItemKind::Note,
            "Timber joinery notes & cedar finish tests",
            "Kanawa-tsugi splice holds remarkably well under tension; bench checklist for tung oil + citrus solvent finish on the bookshelf stiles.",
            Some("Quick note"),
            None,
            false,
            false,
            CardMetadata::default(),
        ),
        make_demo_card_with_picture(
            "demo-book-2",
            ItemKind::Book,
            "In Praise of Shadows",
            "Jun'ichirō Tanizaki · On Kyoto temple eaves, lacquerware, and paper screens.",
            Some("EPUB · 64 pp"),
            None,
            Some("samples/sudden-shower.webp"),
            Some(&["#597081", "#aa9e88", "#d6cdaf", "#1d242d", "#46494c"]),
            false,
            false,
            CardMetadata {
                author: Some(json!("Jun'ichirō Tanizaki")),
                media_width: Some(json!(594)),
                media_height: Some(json!(900)),
                ..CardMetadata::default()
            },
        ),
        make_demo_card(
            "demo-post-1",
            ItemKind::Post,
            "Mara Okafor's post",
            "",
            Some("x.com"),
            Some("https://x.com/maraokafor/status/1"),
            false,
            false,
            CardMetadata {
                social: Some(json!({
                    "authorName": "Mara Okafor",
                    "authorHandle": "maraokafor",
                    "avatarPath": "assets/items/demo-post-1/avatar.webp",
                    "replyTo": { "handle": "designcraft" },
                    "text": "The best desktop software respects muscle memory — real OS menus, instant keyboard navigation, and zero webview jank.",
                    "quote": {
                        "authorName": "Tomas Rey",
                        "authorHandle": "tomas_rey",
                        "text": "Once a library opens in a single frame and keeps everything in local SQLite, you stop hesitating before saving a reference."
                    },
                    "poll": [
                        { "label": "Warm paper & ink", "votes": 148 },
                        { "label": "High-contrast dark", "votes": 62 },
                        { "label": "Follow system", "votes": 90 }
                    ],
                    "linkCard": {
                        "domain": "localfirst.org",
                        "title": "Field notes on fast native libraries",
                        "description": "Why retained UI trees and SQLite outlast browser tabs.",
                        "large": false,
                        "imagePath": "assets/items/demo-post-1/card.webp"
                    }
                })),
                ..CardMetadata::default()
            },
        ),
        make_demo_card_with_picture(
            "demo-image-3",
            ItemKind::Image,
            "The Great Wave off Kanagawa",
            "Katsushika Hokusai, Thirty-Six Views of Mount Fuji — indigo woodblock impression.",
            Some("Woodblock print · WEBP"),
            None,
            Some("samples/great-wave.webp"),
            Some(&["#385874", "#7a8a91", "#c0c4b8", "#efe0c0", "#f2edda"]),
            false,
            false,
            CardMetadata {
                media_width: Some(json!(1440)),
                media_height: Some(json!(986)),
                ..CardMetadata::default()
            },
        ),
        make_demo_card(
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
        make_demo_card_with_picture(
            "demo-image-4",
            ItemKind::Image,
            "Earthrise over the lunar horizon",
            "Apollo 8 Hasselblad photograph captured from lunar orbit on December 24, 1968.",
            Some("NASA · WEBP"),
            None,
            Some("samples/earthrise.webp"),
            Some(&["#0d1016", "#2f5d90", "#63665f", "#a9b7c6", "#e4e7ea"]),
            false,
            false,
            CardMetadata {
                media_width: Some(json!(1200)),
                media_height: Some(json!(1200)),
                ..CardMetadata::default()
            },
        ),
        make_demo_card(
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
    ]
}

fn demo_media_and_misc_cards() -> Vec<LibraryCard> {
    let mut pdf = make_demo_card(
        "demo-pdf-1",
        ItemKind::Pdf,
        "GPU-Accelerated Vector Rasterization with Analytic Anti-Aliasing",
        "SIGGRAPH technical paper on subpixel coverage, signed distance fields, and retained tile damage.",
        Some("PDF · 3 pages"),
        None,
        false,
        false,
        CardMetadata {
            pdf_page_count: Some(json!(3)),
            file_size_bytes: Some(json!(15_113)),
            ..CardMetadata::default()
        },
    );
    pdf.local_asset_path = Some("samples/vector-rasterization.pdf".to_owned());
    "Interactive desktop interfaces demand crisp curves, readable subpixel typography, and predictable frame pacing across 120 Hz displays. Tile-binned analytic coverage evaluates closed-form winding area for quadratic and cubic Bezier segments while tracking retained tile damage between frames."
        .clone_into(&mut pdf.ocr_text);

    let mut video = make_demo_card(
        "demo-video-1",
        ItemKind::Video,
        "Aurora over the Southern Horizon — ISS Time-Lapse",
        "Orbital night pass across the southern aurora captured from the International Space Station.",
        Some("nasa.gov · 04:18"),
        Some("https://images.nasa.gov/details/iss-aurora"),
        false,
        false,
        CardMetadata {
            duration_seconds: Some(json!(258)),
            ..CardMetadata::default()
        },
    );
    video.thumbnail_path = Some("samples/aurora-iss.webp".to_owned());
    video.palette = Some(
        ["#3e3b29", "#4c5b2b", "#677448", "#0d0505", "#212011"]
            .into_iter()
            .map(ToOwned::to_owned)
            .collect(),
    );

    vec![
        pdf,
        video,
        make_demo_card(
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
        make_demo_card(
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
    ]
}

fn demo_bodies_and_articles() -> (HashMap<String, String>, HashMap<String, String>) {
    let mut bodies = HashMap::new();
    bodies.insert(
        "demo-note-1".to_owned(),
        "# Timber joinery notes & cedar finish tests\n\nKanawa-tsugi splice holds remarkably well under tension when cut with a 0.2mm kerf.\n\n## Bench checklist\n\n- [x] Cut dry-fit test joint in red cedar offcuts\n- [x] Verify grain runout on both bookshelf stiles\n- [ ] Test tung oil + citrus solvent (1:1) on final face\n- [ ] Label mortise depth stops at 22mm".to_owned(),
    );
    bodies.insert(
        "demo-note-2".to_owned(),
        "18.5g washed Ethiopian, 93°C, 38g yield in 29 seconds.\n\nBright bergamot finish; backing off one click on the burrs opened up honeyed sweetness.\n\n- [x] Log dose and extraction ratio\n- [ ] Compare against natural-process lot tomorrow".to_owned(),
    );
    bodies.insert(
        "demo-quote-1".to_owned(),
        "Simplicity is about subtracting the obvious and adding the meaningful.".to_owned(),
    );

    let mut articles = HashMap::new();
    articles.insert(
        "demo-article-1".to_owned(),
        "Good reference tools feel like a quiet studio table. You set down a book, clip a paragraph, sketch a margin note, and return weeks later to find everything exactly where your eye expects it.\n\n![Wheat field in warm afternoon light](samples/wheat-field.webp)\n\n## Three Qualities of Calm Software\n\n1. **Immediate response** — every keystroke, scroll, and search query lands on the very next frame.\n2. **Warm legibility** — [typographic craft](https://example.org/typography) and ink-and-paper tones that remain restful across hours of reading.\n3. **Local ownership** — [local-first software](https://example.org/local-first) where your library lives in a single inspectable SQLite file on your machine.\n\n> “The details are not the details. They make the design.” — Charles Eames\n\n```rust\nlet lanes = compute_lane_count(width, 268.0, 14.0);\nlet layout = solve_masonry(&heights, width, lanes, 14.0);\n```\n".to_owned(),
    );

    (bodies, articles)
}

fn demo_spaces_and_members() -> (
    Vec<Space>,
    HashMap<String, std::collections::HashSet<String>>,
) {
    let spaces = vec![
        Space {
            id: "space-design".to_owned(),
            name: "Design & Craft".to_owned(),
            color: SpaceColor::Orange,
            kind: SpaceKind::Regular,
            query: SpaceQuery::default(),
            position: 1,
            created_at: DEMO_BASE_TS,
            updated_at: DEMO_BASE_TS,
            item_count: Some(8),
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
            created_at: DEMO_BASE_TS,
            updated_at: DEMO_BASE_TS,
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
            created_at: DEMO_BASE_TS,
            updated_at: DEMO_BASE_TS,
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
            created_at: DEMO_BASE_TS,
            updated_at: DEMO_BASE_TS,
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
            "demo-book-2",
            "demo-image-1",
            "demo-image-2",
            "demo-image-3",
            "demo-pdf-1",
        ]
        .into_iter()
        .map(ToOwned::to_owned)
        .collect(),
    );

    (spaces, space_members)
}
