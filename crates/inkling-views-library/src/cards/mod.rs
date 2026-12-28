//! Editorial card renderers for all 9 Inkling item kinds plus the inline Add Tile.

mod editorial;
mod media;

use inkling_protocol::{ItemKind, LibraryCard};
use inkling_rune_kit::{InklingTokens, card_shell, icons, kind_badge};
use rune::{El, col, el, icon, row, text};
use rune_kit::Kit;

use inkling_app_state::{CaptureTab, InklingApp};

/// Estimates a deterministic editorial card height (in points) for the masonry lane solver.
#[must_use]
pub fn estimate_card_height(card: &LibraryCard, lane_width: f32) -> f32 {
    let kind = ItemKind::parse_or_default(&card.kind);
    let base = match kind {
        ItemKind::Quote => 186.0,
        ItemKind::Book => 256.0,
        ItemKind::Image => {
            if let (Some(w), Some(h)) = (
                card.metadata
                    .media_width
                    .as_ref()
                    .and_then(serde_json::Value::as_u64),
                card.metadata
                    .media_height
                    .as_ref()
                    .and_then(serde_json::Value::as_u64),
            ) && w > 0
                && h > 0
            {
                #[allow(clippy::cast_precision_loss)]
                let aspect = (h as f32 / w as f32).clamp(0.65, 1.45);
                (lane_width * aspect + 54.0).clamp(180.0, 360.0)
            } else {
                232.0
            }
        }
        ItemKind::Video => 214.0,
        ItemKind::Pdf => 206.0,
        ItemKind::Note => {
            let extra = card.description.as_ref().map_or(0.0, |d| {
                f32::from(u16::try_from(d.len().min(220)).unwrap_or(220)) * 0.28
            });
            152.0 + extra
        }
        ItemKind::Article => {
            let extra = card.description.as_ref().map_or(0.0, |d| {
                f32::from(u16::try_from(d.len().min(200)).unwrap_or(200)) * 0.25
            });
            172.0 + extra
        }
        ItemKind::Post => 176.0,
        ItemKind::File => 136.0,
    };
    base.clamp(128.0, 380.0)
}

/// Renders one editorial library card tailored to its [`ItemKind`].
#[must_use]
pub fn library_card_el(card: &LibraryCard, selected: bool, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let id = card.id.clone();
    let title = card
        .title
        .clone()
        .unwrap_or_else(|| "Untitled item".to_owned());
    let desc = card.description.clone().unwrap_or_default();
    let source = card.source_label.clone().unwrap_or_default();

    let kind = ItemKind::parse_or_default(&card.kind);
    let body = match kind {
        ItemKind::Quote => editorial::quote_card_body(&title, &desc, &t, k),
        ItemKind::Book => editorial::book_card_body(&title, &desc, &source, &t, k),
        ItemKind::Note => editorial::note_card_body(&title, &desc, &t, k),
        ItemKind::Post => editorial::post_card_body(&title, &desc, &source, &t, k),
        ItemKind::Article => editorial::article_card_body(card, &title, &desc, &source, &t, k),
        ItemKind::Image => media::image_card_body(&title, &desc, &source, &t, k),
        ItemKind::Video => media::video_card_body(&title, &desc, &source, &t, k),
        ItemKind::Pdf => media::pdf_card_body(&title, &desc, &source, &t, k),
        ItemKind::File => media::file_card_body(kind, &title, &desc, &source, &t, k),
    };

    let select_id = id.clone();
    let open_id = id.clone();

    let header_actions = row()
        .w_full()
        .items_center()
        .justify_between()
        .px(14.0)
        .py(10.0)
        .child(kind_badge(kind, k))
        .child(
            row()
                .key(format!("card-select-{select_id}"))
                .role("checkbox")
                .label(format!("Select {title}"))
                .checked(selected)
                .focusable(true)
                .size(24.0, 24.0)
                .radius(6.0)
                .center()
                .fill(if selected { t.accent } else { t.sunken })
                .border(1.0, if selected { t.accent } else { t.border })
                .on_press(move |s: &mut InklingApp| s.toggle_select(&select_id))
                .child(if selected {
                    icon(&icons::CHECK, 12.0).color(t.on_accent)
                } else {
                    el().size(12.0, 12.0)
                }),
        );

    card_shell(selected, k)
        .key(format!("card-{id}"))
        .role("button")
        .focusable(true)
        .on_press(move |s: &mut InklingApp| s.open_item(open_id.clone()))
        .child(header_actions)
        .child(body)
}

/// Tactile inline "+ Add to library" tile placed at the start of the grid.
#[must_use]
pub fn add_tile_el(k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    col()
        .key("library-add-tile")
        .role("button")
        .focusable(true)
        .w_full()
        .h(148.0)
        .radius(14.0)
        .center()
        .gap(10.0)
        .fill(t.sunken)
        .border(1.0, t.border_strong)
        .on_press(|s: &mut InklingApp| s.open_capture(CaptureTab::Note))
        .child(
            row()
                .size(36.0, 36.0)
                .radius(10.0)
                .center()
                .fill(t.accent_soft)
                .border(1.0, t.accent)
                .child(icon(&icons::PLUS, 18.0).color(t.accent_strong)),
        )
        .child(
            text("Capture something")
                .font(inkling_rune_kit::sized(k.ty.ui_medium, 13.5))
                .color(t.ink_strong),
        )
        .child(
            text("Note, quote, URL, or bookmarks")
                .font(inkling_rune_kit::sized(k.ty.small, 11.5))
                .color(t.muted),
        )
}
