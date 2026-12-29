//! Media & document card bodies: full-bleed Image, Video, paper-in-pocket PDF, and File.

use super::editorial::paper_pocket_card;
use super::picture_frame_rounded;
use inkling_app_state::{Pictures, picture_path};
use inkling_protocol::{ItemKind, LibraryCard};
use inkling_rune_kit::{InklingTokens, icons};
use rune::{El, col, icon, row, text};
use rune_kit::Kit;

/// The height of a video poster frame.
const FRAME_HEIGHT: f32 = 160.0;
/// The column width that a picture's shape is measured against.
const TYPICAL_WIDTH: f32 = 300.0;

/// A picture keeps its own shape, within limits that stop it taking over the grid.
fn picture_height(card: &LibraryCard) -> f32 {
    let size =
        |value: &Option<serde_json::Value>| value.as_ref().and_then(serde_json::Value::as_f64);
    match (
        size(&card.metadata.media_width),
        size(&card.metadata.media_height),
    ) {
        (Some(width), Some(height)) if width > 0.0 && height > 0.0 => {
            #[allow(clippy::cast_possible_truncation)]
            let shape = (height / width) as f32;
            (TYPICAL_WIDTH * shape).clamp(150.0, 320.0)
        }
        _ => 210.0,
    }
}

/// Full-bleed rounded image card with zero extra chrome (matching Inkling's pure media grid).
pub(super) fn image_card_body(
    card: &LibraryCard,
    pictures: &Pictures,
    title: &str,
    source: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    let height = picture_height(card);
    picture_frame_rounded(
        card,
        pictures,
        height,
        16.0,
        None,
        col()
            .w_full()
            .h(height)
            .center()
            .fill(t.item.stage)
            .px(16.0)
            .gap(8.0)
            .child(icon(&icons::IMAGE, 24.0).color(t.kind.image))
            .child(
                text(title.to_owned())
                    .font(inkling_rune_kit::sized(k.ty.ui_medium, 13.0))
                    .color(t.ink_soft)
                    .wrap(),
            )
            .child(
                text(if source.is_empty() {
                    "Image".to_owned()
                } else {
                    source.to_owned()
                })
                .font(inkling_rune_kit::sized(k.ty.mono, 10.5))
                .color(t.faint),
            ),
    )
}

pub(super) fn video_card_body(
    card: &LibraryCard,
    pictures: &Pictures,
    title: &str,
    desc: &str,
    source: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    if picture_path(card).is_some() {
        return picture_frame_rounded(
            card,
            pictures,
            FRAME_HEIGHT,
            16.0,
            Some(play_button(t)),
            paper_pocket_card(
                ItemKind::Video,
                (!source.is_empty()).then(|| source.to_owned()),
                title,
                desc,
                None,
                t,
                k,
            ),
        );
    }
    paper_pocket_card(
        ItemKind::Video,
        (!source.is_empty()).then(|| source.to_owned()),
        title,
        desc,
        None,
        t,
        k,
    )
}

fn play_button(t: &InklingTokens) -> El {
    row()
        .size(40.0, 40.0)
        .radius(999.0)
        .center()
        .fill(t.scrim)
        .border(1.5, t.on_accent)
        .child(icon(&icons::VIDEO, 16.0).color(t.on_accent))
}

pub(super) fn pdf_card_body(
    card: &LibraryCard,
    title: &str,
    desc: &str,
    source: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    let footnote = card
        .metadata
        .pdf_page_count
        .as_ref()
        .and_then(serde_json::Value::as_u64)
        .map(|p| {
            if p == 1 {
                "1 page".to_owned()
            } else {
                format!("{p} pages")
            }
        })
        .or_else(|| (!source.is_empty()).then(|| source.to_owned()));
    paper_pocket_card(ItemKind::Pdf, footnote, title, desc, Some("pdf"), t, k)
}

pub(super) fn file_card_body(
    title: &str,
    desc: &str,
    source: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    let ext = title
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .filter(|e| !e.is_empty() && e.len() <= 6);
    let clean_title = ext
        .as_deref()
        .and_then(|_| title.rsplit_once('.').map(|(stem, _)| stem))
        .filter(|s| !s.is_empty())
        .unwrap_or(title);
    paper_pocket_card(
        ItemKind::File,
        (!source.is_empty()).then(|| source.to_owned()),
        clean_title,
        desc,
        ext.as_deref(),
        t,
        k,
    )
}
