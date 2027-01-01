//! Compact Quick Preview modal triggered with Spacebar on a focused library card.

use crate::cards::{card_title, picture_frame_rounded};
use inkling_app_state::{InklingApp, picture_path};
use inkling_protocol::ItemKind;
use inkling_rune_kit::{InklingTokens, hairline, icons, kind_eyebrow};
use rune::{El, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};

/// Renders a compact Quick Preview modal for `item_id` with Open in Detail and Trash actions.
#[must_use]
pub fn quick_preview_modal_view(s: &InklingApp, item_id: &str, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let Some(card) = s.library.card_by_id(item_id) else {
        return quick_preview_missing_card(k);
    };

    col()
        .key("quick-preview-modal")
        .w(600.0)
        .radius(14.0)
        .fill(t.raised)
        .border(1.0, t.border_strong)
        .clip_rounded(14.0)
        .child(quick_preview_content(s, card, k))
        .child(hairline(k))
        .child(quick_preview_footer(card, k))
}

fn quick_preview_missing_card(k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    col()
        .key("quick-preview-missing")
        .w(440.0)
        .padding(24.0)
        .gap(12.0)
        .radius(14.0)
        .fill(t.raised)
        .border(1.0, t.border_strong)
        .child(
            text("Item no longer exists.")
                .font(inkling_rune_kit::sized(k.ty.ui, 13.5))
                .color(t.muted),
        )
}

fn quick_preview_content(s: &InklingApp, card: &inkling_protocol::LibraryCard, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let title = card_title(card);
    let body_preview = s
        .library
        .bodies
        .get(&card.id)
        .map(String::as_str)
        .filter(|b| !b.trim().is_empty())
        .or(card.description.as_deref())
        .unwrap_or("No preview text yet.");
    let source_meta = card
        .source_label
        .as_deref()
        .or(card.source_url.as_deref())
        .unwrap_or("Local library");

    col()
        .w_full()
        .px(24.0)
        .pt(18.0)
        .pb(20.0)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(kind_eyebrow(ItemKind::parse_or_default(&card.kind), k))
                .child(
                    IconButton::new(&icons::CLOSE)
                        .variant(IconButtonVariant::GhostMuted)
                        .control_size(ControlSize::Regular)
                        .label("Close preview")
                        .on_press(InklingApp::close_modal)
                        .build(k)
                        .key("quick-preview-close-btn"),
                ),
        )
        .child(
            text(title)
                .font(inkling_rune_kit::sized(k.ty.body_medium, 21.0))
                .color(t.ink_strong)
                .wrap(),
        )
        .child(
            text(source_meta)
                .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                .color(t.muted)
                .wrap(),
        )
        .children(picture_path(card).map(|_| {
            el().key("quick-preview-picture")
                .w_full()
                .child(picture_frame_rounded(
                    card,
                    &s.pictures,
                    320.0,
                    10.0,
                    None,
                    el().w_full().h(320.0),
                ))
        }))
        .child(
            col()
                .key("quick-preview-body")
                .w_full()
                .h(if picture_path(card).is_some() {
                    96.0
                } else {
                    320.0
                })
                .scroll(rune::ScrollSpec::default())
                .child(
                    text(body_preview)
                        .font(inkling_rune_kit::sized(k.ty.ui, 13.5))
                        .color(t.ink_soft)
                        .wrap(),
                ),
        )
}

fn quick_preview_footer(card: &inkling_protocol::LibraryCard, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let open_id = card.id.clone();
    let trash_id = card.id.clone();
    let archived = card.archived;

    row()
        .w_full()
        .items_center()
        .justify_between()
        .px(20.0)
        .py(12.0)
        .fill(t.surface)
        .child(
            Button::new(if archived { "Restore" } else { "Trash" })
                .variant(if archived {
                    ButtonVariant::Ghost
                } else {
                    ButtonVariant::Danger
                })
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp| {
                    app.set_item_archived(&trash_id, !archived);
                    app.library.focused_card_index = None;
                    app.close_modal();
                })
                .build(k)
                .key("quick-preview-trash-btn"),
        )
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(
                    Button::new("Close")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Regular)
                        .on_press(InklingApp::close_modal)
                        .build(k)
                        .key("quick-preview-cancel-btn"),
                )
                .child(
                    Button::new("Open in Detail")
                        .variant(ButtonVariant::Submit)
                        .control_size(ControlSize::Regular)
                        .on_press(move |app: &mut InklingApp| {
                            app.open_item(open_id.clone());
                        })
                        .build(k)
                        .key("quick-preview-open-btn"),
                ),
        )
}
