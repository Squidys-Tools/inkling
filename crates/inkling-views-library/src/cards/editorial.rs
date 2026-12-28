//! Text-first editorial card bodies: Quote, Book, Note, Post, and Article.

use inkling_protocol::LibraryCard;
use inkling_rune_kit::{InklingTokens, icons};
use rune::{El, col, el, icon, row, text};
use rune_kit::Kit;

pub(super) fn quote_card_body(quote: &str, attribution: &str, t: &InklingTokens, k: &Kit) -> El {
    col()
        .w_full()
        .px(16.0)
        .py(6.0)
        .pb(16.0)
        .gap(10.0)
        .child(
            text("“")
                .font(inkling_rune_kit::sized(k.ty.body_medium, 26.0))
                .color(t.card.quote_mark),
        )
        .child(
            text(quote.to_owned())
                .font(inkling_rune_kit::sized(k.ty.body_medium, 15.0))
                .color(t.card.quote_text)
                .wrap(),
        )
        .child(el().w(36.0).h(1.0).fill(t.card.quote_rule))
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
        .px(14.0)
        .py(4.0)
        .pb(14.0)
        .gap(10.0)
        .child(
            row()
                .w_full()
                .h(148.0)
                .radius(10.0)
                .fill(cloth)
                .border(1.0, t.card.paper_edge)
                .clip_rounded(14.0)
                .child(el().w(10.0).h_full().fill(t.scrim))
                .child(
                    col()
                        .grow(1.0)
                        .h_full()
                        .padding(14.0)
                        .justify_between()
                        .child(
                            text(title.to_owned())
                                .font(inkling_rune_kit::sized(k.ty.body_medium, 15.0))
                                .color(t.book.foil)
                                .wrap(),
                        )
                        .child(
                            text(author.to_owned())
                                .font(inkling_rune_kit::sized(k.ty.small, 11.0))
                                .color(t.book.page)
                                .wrap(),
                        ),
                ),
        )
        .child(
            text(if meta.is_empty() {
                "Book".to_owned()
            } else {
                meta.to_owned()
            })
            .font(inkling_rune_kit::sized(k.ty.small, 11.5))
            .color(t.muted),
        )
}

pub(super) fn note_card_body(title: &str, desc: &str, t: &InklingTokens, k: &Kit) -> El {
    col()
        .w_full()
        .px(16.0)
        .py(4.0)
        .pb(16.0)
        .gap(8.0)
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
    col()
        .w_full()
        .px(16.0)
        .py(4.0)
        .pb(16.0)
        .gap(8.0)
        .child(
            text(title.to_owned())
                .font(inkling_rune_kit::sized(k.ty.ui, 13.5))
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

pub(super) fn article_card_body(
    card: &LibraryCard,
    title: &str,
    desc: &str,
    source: &str,
    t: &InklingTokens,
    k: &Kit,
) -> El {
    let mut footer_parts = Vec::new();
    if !source.is_empty() {
        footer_parts.push(source.to_owned());
    }
    if let Some(mins) = card
        .metadata
        .reading_minutes
        .as_ref()
        .and_then(serde_json::Value::as_u64)
    {
        footer_parts.push(format!("{mins} min read"));
    }
    let footer = footer_parts.join(" · ");

    col()
        .w_full()
        .px(16.0)
        .py(4.0)
        .pb(16.0)
        .gap(8.0)
        .child(
            text(title.to_owned())
                .font(inkling_rune_kit::sized(k.ty.body_medium, 15.0))
                .color(t.ink_strong)
                .wrap(),
        )
        .child(
            text(desc.to_owned())
                .font(inkling_rune_kit::sized(k.ty.ui, 12.5))
                .color(t.card.article_muted)
                .wrap(),
        )
        .child(el().w_full().h(1.0).fill(t.border))
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    text(if footer.is_empty() {
                        "Web article".to_owned()
                    } else {
                        footer
                    })
                    .font(inkling_rune_kit::sized(k.ty.small, 11.0))
                    .color(t.muted),
                )
                .child(icon(&icons::EXTERNAL_LINK, 12.0).color(t.faint)),
        )
}
