//! Text-first editorial card bodies: Quote, Book, Note, Post, and Article.

use inkling_protocol::LibraryCard;
use inkling_rune_kit::{InklingTokens, hairline, icons};
use rune::{El, col, el, icon, row, text};
use rune_kit::Kit;

pub(super) fn quote_card_body(quote: &str, attribution: &str, t: &InklingTokens, k: &Kit) -> El {
    col()
        .w_full()
        .px(18.0)
        .pb(18.0)
        .gap(10.0)
        .child(
            text("“")
                .font(inkling_rune_kit::sized(k.ty.body_medium, 34.0))
                .color(t.card.quote_mark),
        )
        .child(
            text(quote.to_owned())
                .font(inkling_rune_kit::sized(k.ty.body_medium, 16.0))
                .color(t.card.quote_text)
                .wrap(),
        )
        .child(el().w(32.0).h(1.0).fill(t.card.quote_rule))
        .child(
            text(if attribution.is_empty() {
                "Saved quote".to_owned()
            } else {
                attribution.to_owned()
            })
            .font(inkling_rune_kit::sized(k.ty.small, 11.5))
            .color(t.card.quote_kicker)
            .wrap(),
        )
}

pub(super) fn book_card_body(
    title: &str,
    author: &str,
    meta: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    let cloth = match title.len() % 5 {
        0 => t.book.cloth_rust,
        1 => t.book.cloth_teal,
        2 => t.book.cloth_navy,
        3 => t.book.cloth_olive,
        _ => t.book.cloth_plum,
    };
    col()
        .w_full()
        .px(16.0)
        .pb(16.0)
        .gap(10.0)
        .child(
            row()
                .w_full()
                .h(164.0)
                .radius(8.0)
                .fill(cloth)
                .border(1.0, t.card.paper_edge)
                .clip_rounded(8.0)
                // Spine groove, then a hairline crease where the cover hinges.
                .child(el().w(10.0).h_full().fill(t.scrim))
                .child(el().w(1.0).h_full().fill(t.card.paper_edge))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .h_full()
                        .px(14.0)
                        .py(16.0)
                        .justify_between()
                        .child(
                            col()
                                .w_full()
                                .gap(10.0)
                                .child(
                                    text(title.to_owned())
                                        .font(inkling_rune_kit::sized(k.ty.body_medium, 16.0))
                                        .color(t.book.foil)
                                        .wrap(),
                                )
                                .child(el().w(24.0).h(1.0).fill(t.book.foil)),
                        )
                        .child(
                            text(author.to_owned())
                                .font(inkling_rune_kit::sized(k.ty.small_medium, 11.0))
                                .color(t.book.foil)
                                .wrap(),
                        ),
                )
                // Cream page block showing past the fore-edge of the cover.
                .child(el().w(4.0).h_full().fill(t.book.page)),
        )
        .child(
            text(if meta.is_empty() {
                "Book".to_owned()
            } else {
                meta.to_owned()
            })
            .font(inkling_rune_kit::sized(k.ty.mono, 10.5))
            .color(t.muted),
        )
}

pub(super) fn note_card_body(title: &str, desc: &str, t: &InklingTokens, k: &Kit) -> El {
    col()
        .w_full()
        .px(16.0)
        .pt(2.0)
        .pb(18.0)
        .gap(8.0)
        .child(el().w(20.0).h(2.0).radius(1.0).fill(t.accent))
        .child(
            text(title.to_owned())
                .font(inkling_rune_kit::sized(k.ty.ui_medium, 14.5))
                .color(t.ink_strong)
                .wrap(),
        )
        .child(
            text(desc.to_owned())
                .font(inkling_rune_kit::sized(k.ty.ui, 12.5))
                .color(t.ink_soft)
                .wrap(),
        )
}

pub(super) fn post_card_body(
    title: &str,
    desc: &str,
    source: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    // Posts saved from X arrive titled "@handle: body"; set the handle apart as a byline.
    let (handle, lead) = match title.split_once(':') {
        Some((h, rest)) if h.starts_with('@') && !h.contains(' ') => (Some(h), rest.trim_start()),
        _ => (None, title),
    };
    let mut body = col().w_full().px(16.0).pt(2.0).pb(16.0).gap(8.0);
    if let Some(h) = handle {
        body = body.child(
            text(h.to_owned())
                .font(inkling_rune_kit::sized(k.ty.small_medium, 11.5))
                .color(t.accent_strong),
        );
    }
    body.child(
        text(lead.to_owned())
            .font(inkling_rune_kit::sized(k.ty.body_medium, 14.5))
            .color(t.ink_strong)
            .wrap(),
    )
    .child(
        text(desc.to_owned())
            .font(inkling_rune_kit::sized(k.ty.small, 12.0))
            .color(t.muted)
            .wrap(),
    )
    .child(
        text(source.to_owned())
            .font(inkling_rune_kit::sized(k.ty.mono, 10.5))
            .color(t.faint),
    )
}

/// `domain · N min read`, shown as the article card's eyebrow.
pub(super) fn article_meta(card: &LibraryCard, source: &str) -> String {
    let mut parts = Vec::new();
    if !source.is_empty() {
        parts.push(source.to_owned());
    }
    if let Some(mins) = card
        .metadata
        .reading_minutes
        .as_ref()
        .and_then(serde_json::Value::as_u64)
    {
        parts.push(format!("{mins} min read"));
    }
    if parts.is_empty() {
        "Web article".to_owned()
    } else {
        parts.join(" · ")
    }
}

pub(super) fn article_card_body(title: &str, desc: &str, t: &InklingTokens, k: &Kit) -> El {
    col()
        .w_full()
        .px(16.0)
        .pt(2.0)
        .pb(14.0)
        .gap(8.0)
        .child(
            text(title.to_owned())
                .font(inkling_rune_kit::sized(k.ty.body_medium, 15.5))
                .color(t.ink_strong)
                .wrap(),
        )
        .child(
            text(desc.to_owned())
                .font(inkling_rune_kit::sized(k.ty.ui, 12.5))
                .color(t.card.article_muted)
                .wrap(),
        )
        .child(el().w_full().pt(4.0).child(hairline(k)))
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    text("Read the original")
                        .font(inkling_rune_kit::sized(k.ty.small, 11.0))
                        .color(t.faint),
                )
                .child(icon(&icons::EXTERNAL_LINK, 12.0).color(t.faint)),
        )
}
