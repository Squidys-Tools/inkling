//! Compact Quick Preview modal triggered with Spacebar on a focused library card.

use inkling_app_state::InklingApp;
use inkling_protocol::ItemKind;
use inkling_rune_kit::{InklingTokens, hairline, icons, kind_badge};
use rune::{El, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};

/// Renders a compact Quick Preview modal for `item_id` with Open Full and Trash actions.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn quick_preview_modal_view(s: &InklingApp, item_id: &str, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let Some(card) = s.library.card_by_id(item_id) else {
        return col()
            .key("quick-preview-missing")
            .w(440.0)
            .padding(24.0)
            .gap(12.0)
            .radius(18.0)
            .fill(t.surface)
            .border(1.0, t.border_strong)
            .child(
                text("Item no longer exists.")
                    .font(inkling_rune_kit::sized(k.ty.ui, 13.5))
                    .color(t.muted),
            );
    };

    let title = card
        .title
        .clone()
        .unwrap_or_else(|| "Untitled item".to_owned());
    let body_preview = s
        .library
        .bodies
        .get(&card.id)
        .filter(|b| !b.trim().is_empty())
        .cloned()
        .or_else(|| card.description.clone())
        .unwrap_or_else(|| "No preview text yet.".to_owned());
    let open_id = card.id.clone();
    let trash_id = card.id.clone();
    let archived = card.archived;

    col()
        .key("quick-preview-modal")
        .w(600.0)
        .padding(24.0)
        .gap(14.0)
        .radius(18.0)
        .fill(t.surface)
        .border(1.0, t.border_strong)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(kind_badge(ItemKind::parse_or_default(&card.kind), k))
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
                .font(inkling_rune_kit::sized(k.ty.body_medium, 20.0))
                .color(t.ink_strong)
                .wrap(),
        )
        .child(
            text(body_preview.chars().take(600).collect::<String>())
                .font(inkling_rune_kit::sized(k.ty.ui, 13.5))
                .color(t.ink_soft)
                .wrap(),
        )
        .child(hairline(k))
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    Button::new(if archived { "Restore" } else { "Trash" })
                        .variant(if archived {
                            ButtonVariant::Neutral
                        } else {
                            ButtonVariant::Danger
                        })
                        .control_size(ControlSize::Regular)
                        .on_press(move |app: &mut InklingApp| {
                            app.set_item_archived(&trash_id, !archived);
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
                            Button::new("Open & Edit")
                                .variant(ButtonVariant::Submit)
                                .control_size(ControlSize::Regular)
                                .on_press(move |app: &mut InklingApp| {
                                    app.open_item(open_id.clone());
                                })
                                .build(k)
                                .key("quick-preview-open-btn"),
                        ),
                ),
        )
}
