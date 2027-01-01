//! Reusable warm-editorial UI primitives for Inkling built on `rune` and `rune-kit`.

use inkling_protocol::{ItemKind, SpaceColor};
use rune::{Color, El, Icon, TextStyle, col, el, icon, row, text};
use rune_kit::Kit;

use crate::icons;
use crate::palette::InklingTokens;

/// Returns a [`TextStyle`] derived from `base` at a custom point size with proportional line height.
#[must_use]
pub fn sized(base: TextStyle, size: f32) -> TextStyle {
    TextStyle {
        size,
        line_height: (size * 1.4).round(),
        ..base
    }
}

/// Subtle 1pt horizontal hairline divider in Inkling's warm border tone.
#[must_use]
pub fn hairline(k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    el().w_full().h(1.0).fill(t.border)
}

/// Editorial uppercase tracked section eyebrow (`SPACES`, `LIBRARY`, `APPEARANCE`, etc.).
#[must_use]
pub fn section_eyebrow(label: impl Into<String>, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    text(label.into().to_uppercase())
        .font(sized(k.ty.small_medium, 10.5).tracking(0.08))
        .color(t.muted)
}

/// Crisp keyboard shortcut keycap pill (`⌘K`, `Esc`, `⇧⌘B`).
#[must_use]
pub fn kbd_pill(shortcut: impl Into<String>, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    row()
        .px(5.0)
        .py(1.0)
        .radius(4.0)
        .border(1.0, t.border)
        .child(
            text(shortcut.into())
                .font(sized(k.ty.mono, 10.0))
                .color(t.muted),
        )
}

/// Colored Space indicator dot.
#[must_use]
pub fn space_dot(color: SpaceColor, size: f32, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    el().size(size, size)
        .radius(size * 0.5)
        .fill(t.space.for_space(color))
}

/// Compact 20x20 rounded-square sidebar tile for a Pile or Trail.
#[must_use]
pub fn space_tile(color: SpaceColor, is_smart: bool, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let hue = t.space.for_space(color);
    let tile = row()
        .size(20.0, 20.0)
        .radius(6.0)
        .center()
        .fill(t.sunken)
        .border(1.0, hue);
    if is_smart {
        tile.child(icon(&icons::SPARKLES, 11.0).color(hue))
    } else {
        tile.child(el().size(6.0, 6.0).radius(3.0).fill(hue))
    }
}

/// Returns the canonical vector [`Icon`] for an [`ItemKind`].
#[must_use]
pub fn icon_for_kind(kind: ItemKind) -> &'static Icon {
    match kind {
        ItemKind::Note => &icons::NOTE,
        ItemKind::Quote => &icons::QUOTE,
        ItemKind::Article | ItemKind::Post => &icons::LINK,
        ItemKind::Image => &icons::IMAGE,
        ItemKind::Book => &icons::BOOK,
        ItemKind::Video => &icons::VIDEO,
        ItemKind::Pdf | ItemKind::File => &icons::FILE,
    }
}

/// Human-readable singular label for an [`ItemKind`] (`Article`, `PDF`, `Post`, …).
#[must_use]
pub const fn kind_label(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Article => "Article",
        ItemKind::Note => "Note",
        ItemKind::Quote => "Quote",
        ItemKind::Image => "Image",
        ItemKind::Pdf => "PDF",
        ItemKind::Book => "Book",
        ItemKind::Video => "Video",
        ItemKind::Post => "Post",
        ItemKind::File => "File",
    }
}

/// Quiet editorial kind marker: a small dot in the kind's hue beside a tracked
/// uppercase label, with no fill or border. Prefer this over [`kind_badge`] on cards.
#[must_use]
pub fn kind_eyebrow(kind: ItemKind, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    row()
        .items_center()
        .gap(6.0)
        .child(el().size(5.5, 5.5).radius(2.75).fill(t.kind.for_kind(kind)))
        .child(
            text(kind_label(kind).to_uppercase())
                .font(sized(k.ty.small_medium, 10.0).tracking(0.08))
                .color(t.muted),
        )
}

/// Compact item-kind badge with a dot in that kind's editorial hue.
#[must_use]
pub fn kind_badge(kind: ItemKind, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let hue = t.kind.for_kind(kind);
    let label = kind_label(kind);
    row()
        .items_center()
        .gap(5.0)
        .px(7.0)
        .py(3.0)
        .radius(999.0)
        .fill(t.sunken)
        .border(1.0, t.border)
        .child(el().size(6.0, 6.0).radius(3.0).fill(hue))
        .child(
            text(label)
                .font(sized(k.ty.small_medium, 11.0))
                .color(t.ink_soft),
        )
}

/// Compact status chip (accent, success, danger, or neutral).
#[must_use]
pub fn status_chip(label: impl Into<String>, fg: Color, bg: Color, border: Color, k: &Kit) -> El {
    row()
        .items_center()
        .gap(5.0)
        .px(8.0)
        .py(3.0)
        .radius(999.0)
        .fill(bg)
        .border(1.0, border)
        .child(
            text(label.into())
                .font(sized(k.ty.small_medium, 11.0))
                .color(fg),
        )
}

/// Base editorial card container with Inkling's warm paper rim, rounded corners, and clean clipping.
#[must_use]
pub fn card_shell(selected: bool, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let border_color = if selected {
        t.accent
    } else {
        t.card.words_edge
    };
    let border_width = if selected { 2.0 } else { 1.0 };
    col()
        .w_full()
        .radius(16.0)
        .fill(t.card.words)
        .border(border_width, border_color)
        .clip_rounded(16.0)
}

/// Calm, editorial centered empty state with optional icon, heading, body, and trailing action.
#[must_use]
pub fn empty_state(
    ic: &'static Icon,
    title: impl Into<String>,
    body: impl Into<String>,
    action: Option<El>,
    k: &Kit,
) -> El {
    let t = k.ext::<InklingTokens>();
    let mut stack = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .center()
        .padding(32.0)
        .gap(12.0)
        .child(
            row()
                .size(44.0, 44.0)
                .radius(12.0)
                .center()
                .fill(t.surface)
                .border(1.0, t.border)
                .child(icon(ic, 20.0).color(t.muted)),
        )
        .child(
            text(title.into())
                .font(sized(k.ty.body_medium, 19.0))
                .color(t.ink_strong)
                .wrap(),
        )
        .child(
            text(body.into())
                .font(sized(k.ty.ui, 13.5))
                .color(t.muted)
                .wrap(),
        );
    if let Some(cta) = action {
        stack = stack.child(el().pt(4.0).child(cta));
    }
    stack
}
