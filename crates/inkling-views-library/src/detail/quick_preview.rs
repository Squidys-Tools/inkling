//! Compact Quick Preview modal triggered with Spacebar on a focused library card.

use inkling_app_state::InklingApp;
use inkling_protocol::ItemKind;
use inkling_rune_kit::{InklingTokens, hairline, icons, kind_eyebrow};
use rune::{El, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};

/// Renders a compact Quick Preview modal for `item_id` with Open in Detail and Trash actions.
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
            .radius(14.0)
            .fill(t.raised)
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
    let source_meta = card
        .source_label
        .clone()
        .or_else(|| card.source_url.clone())
        .unwrap_or_else(|| "Local library".to_owned());
    let open_id = card.id.clone();
    let trash_id = card.id.clone();
    let archived = card.archived;

    col()
        .key("quick-preview-modal")
        .w(600.0)
        .radius(14.0)
        .fill(t.raised)
        .border(1.0, t.border_strong)
        .clip_rounded(14.0)
        .child(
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
                .child(
                    col()
                        .key("quick-preview-body")
                        .w_full()
                        .h(320.0)
                        .scroll(rune::ScrollSpec::default())
                        .child(
                            text(body_preview)
                                .font(inkling_rune_kit::sized(k.ty.ui, 13.5))
                                .color(t.ink_soft)
                                .wrap(),
                        ),
                ),
        )
        .child(hairline(k))
        .child(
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
                ),
        )
}
