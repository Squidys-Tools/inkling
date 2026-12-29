//! Media & document card bodies: Image, Video, PDF, and generic File.

use super::picture_frame;
use inkling_app_state::Pictures;
use inkling_protocol::{ItemKind, LibraryCard};
use inkling_rune_kit::{InklingTokens, icon_for_kind, icons};
use rune::{El, col, icon, row, text};
use rune_kit::Kit;

/// The height of a picture or video frame.
const FRAME_HEIGHT: f32 = 132.0;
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
            (TYPICAL_WIDTH * shape).clamp(FRAME_HEIGHT, 300.0)
        }
        _ => 200.0,
    }
}

pub(super) fn image_card_body(
    card: &LibraryCard,
    pictures: &Pictures,
    title: &str,
    desc: &str,
    source: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    col()
        .w_full()
        .px(14.0)
        .pb(16.0)
        .gap(10.0)
        .child(picture_frame(
            card,
            pictures,
            picture_height(card),
            None,
            col()
                .w_full()
                .h(132.0)
                .radius(10.0)
                .center()
                .gap(8.0)
                .fill(t.item.stage)
                .border(1.0, t.border)
                .clip_rounded(10.0)
                .child(icon(&icons::IMAGE, 20.0).color(t.faint))
                .child(
                    text(if source.is_empty() {
                        "Image".to_owned()
                    } else {
                        source.to_owned()
                    })
                    .font(inkling_rune_kit::sized(k.ty.mono, 10.0))
                    .color(t.faint),
                ),
        ))
        .child(
            col()
                .w_full()
                .px(2.0)
                .gap(4.0)
                .child(
                    text(title.to_owned())
                        .font(inkling_rune_kit::sized(k.ty.ui_medium, 13.5))
                        .color(t.ink_strong)
                        .wrap(),
                )
                .child(
                    text(desc.to_owned())
                        .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                        .color(t.muted)
                        .wrap(),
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
    col()
        .w_full()
        .px(14.0)
        .pb(16.0)
        .gap(10.0)
        // Body width is not known here, so the frame height approximates 16:9
        // at the default lane width.
        .child(picture_frame(
            card,
            pictures,
            FRAME_HEIGHT,
            Some(play_button(t)),
            col()
                .w_full()
                .h(FRAME_HEIGHT)
                .radius(10.0)
                .center()
                .fill(t.card.clip_ground)
                .border(1.0, t.border)
                .clip_rounded(10.0)
                .child(play_button(t)),
        ))
        .child(
            col()
                .w_full()
                .px(2.0)
                .gap(4.0)
                .child(
                    text(title.to_owned())
                        .font(inkling_rune_kit::sized(k.ty.ui_medium, 13.5))
                        .color(t.ink_strong)
                        .wrap(),
                )
                .child(
                    text(if desc.is_empty() {
                        source.to_owned()
                    } else {
                        desc.to_owned()
                    })
                    .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                    .color(t.muted)
                    .wrap(),
                ),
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

pub(super) fn pdf_card_body(title: &str, desc: &str, t: &InklingTokens, k: &Kit) -> El {
    col()
        .w_full()
        .px(16.0)
        .pt(2.0)
        .pb(18.0)
        .gap(8.0)
        .child(
            text(title.to_owned())
                .font(inkling_rune_kit::sized(k.ty.ui_medium, 14.5))
                .color(t.ink_strong)
                .wrap(),
        )
        .child(
            text(desc.to_owned())
                .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                .color(t.muted)
                .wrap(),
        )
}

pub(super) fn file_card_body(
    kind: ItemKind,
    title: &str,
    desc: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    col()
        .w_full()
        .px(16.0)
        .pt(2.0)
        .pb(16.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(icon(icon_for_kind(kind), 14.0).color(t.faint))
                .child(
                    text(title.to_owned())
                        .font(inkling_rune_kit::sized(k.ty.mono, 12.5))
                        .color(t.ink_strong)
                        .wrap(),
                ),
        )
        .child(
            text(desc.to_owned())
                .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                .color(t.muted)
                .wrap(),
        )
}
