//! The question asked before anything is deleted for good.

use inkling_rune_kit::InklingTokens;
use rune::{El, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use inkling_app_state::{DeleteTarget, InklingApp};

/// Renders the confirmation for a permanent delete of `target`.
#[must_use]
pub fn confirm_delete_view(s: &InklingApp, target: &DeleteTarget, k: &Kit) -> El {
    let (title, detail, action) = match target {
        DeleteTarget::Item(id) => {
            let name = s
                .library
                .card_by_id(id)
                .and_then(|card| card.title.as_deref())
                .filter(|title| !title.trim().is_empty())
                .map_or_else(|| "This item".to_owned(), |title| format!("“{title}”"));
            (
                "Delete forever?",
                format!("{name} and its files will be deleted. This can’t be undone."),
                "Delete forever",
            )
        }
        DeleteTarget::Trash => {
            let count = s.library.cards.iter().filter(|c| c.archived).count();
            let what = if count == 1 {
                "1 item in the Trash, and its files,".to_owned()
            } else {
                format!("{count} items in the Trash, and their files,")
            };
            (
                "Empty Trash?",
                format!("{what} will be deleted. This can’t be undone."),
                "Empty Trash",
            )
        }
    };

    let action = Button::new(action)
        .variant(ButtonVariant::Danger)
        .control_size(ControlSize::Regular)
        .on_press(InklingApp::confirm_delete)
        .build(k)
        .key("confirm-delete-btn");
    dialog("confirm-delete", title, detail, action, k)
}

/// A question with a Cancel button beside the `action` that answers yes.
pub(crate) fn dialog(name: &str, title: &str, detail: String, action: El, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    col()
        .key(format!("{name}-modal"))
        .w(400.0)
        .padding(24.0)
        .gap(12.0)
        .radius(18.0)
        .fill(t.surface)
        .border(1.0, t.border_strong)
        .child(
            text(title.to_owned())
                .font(inkling_rune_kit::sized(k.ty.body_medium, 17.0))
                .color(t.ink_strong),
        )
        .child(
            text(detail)
                .font(inkling_rune_kit::sized(k.ty.ui, 13.0))
                .color(t.ink_soft)
                .wrap(),
        )
        .child(
            row()
                .w_full()
                .pt(8.0)
                .justify_end()
                .gap(8.0)
                .child(
                    Button::new("Cancel")
                        .variant(ButtonVariant::Neutral)
                        .control_size(ControlSize::Regular)
                        .on_press(InklingApp::close_modal)
                        .build(k)
                        .key(format!("{name}-cancel-btn")),
                )
                .child(action),
        )
}
