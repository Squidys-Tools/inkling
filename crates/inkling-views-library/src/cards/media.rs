//! Media & document card bodies: Image, Video, PDF, and generic File.

use inkling_protocol::ItemKind;
use inkling_rune_kit::{InklingTokens, icon_for_kind, icons};
use rune::{El, col, icon, row, text};
use rune_kit::Kit;

pub(super) fn image_card_body(
    title: &str,
    desc: &str,
    source: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    col()
        .w_full()
        .px(14.0)
        .py(4.0)
        .pb(14.0)
        .gap(10.0)
        .child(
            col()
                .w_full()
                .h(124.0)
                .radius(10.0)
                .center()
                .fill(t.item.stage)
                .border(1.0, t.border)
                .gap(6.0)
                .child(icon(&icons::IMAGE, 24.0).color(t.kind.image))
                .child(
                    text(if source.is_empty() {
                        "Image".to_owned()
                    } else {
                        source.to_owned()
                    })
                    .font(inkling_rune_kit::sized(k.ty.mono, 10.5))
                    .color(t.muted),
                ),
        )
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
        )
}

pub(super) fn video_card_body(
    title: &str,
    desc: &str,
    source: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    col()
        .w_full()
        .px(14.0)
        .py(4.0)
        .pb(14.0)
        .gap(10.0)
        .child(
            col()
                .w_full()
                .h(104.0)
                .radius(10.0)
                .center()
                .fill(t.card.clip_ground)
                .border(1.0, t.border)
                .child(
                    col()
                        .size(38.0, 38.0)
                        .radius(19.0)
                        .center()
                        .fill(t.accent)
                        .child(icon(&icons::VIDEO, 18.0).color(t.on_accent)),
                ),
        )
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
        )
}

pub(super) fn pdf_card_body(
    title: &str,
    desc: &str,
    source: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    col()
        .w_full()
        .px(14.0)
        .py(4.0)
        .pb(14.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .px(10.0)
                .py(8.0)
                .radius(8.0)
                .fill(t.sunken)
                .border(1.0, t.border)
                .child(icon(&icons::FILE, 16.0).color(t.kind.pdf))
                .child(
                    text(if source.is_empty() {
                        "PDF Document".to_owned()
                    } else {
                        source.to_owned()
                    })
                    .font(inkling_rune_kit::sized(k.ty.mono, 11.0))
                    .color(t.ink_soft),
                ),
        )
        .child(
            text(title.to_owned())
                .font(inkling_rune_kit::sized(k.ty.ui_medium, 14.0))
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
    source: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    col()
        .w_full()
        .px(16.0)
        .py(4.0)
        .pb(16.0)
        .gap(6.0)
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(icon(icon_for_kind(kind), 16.0).color(t.kind.for_kind(kind)))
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
        .child(
            text(source.to_owned())
                .font(inkling_rune_kit::sized(k.ty.small, 11.0))
                .color(t.faint),
        )
}
