//! The questions asked before links are imported, and before an import is taken back.

use inkling_protocol::LastLinkImport;
use rune::El;
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use inkling_app_state::{InklingApp, count_links};

use crate::confirm_delete::dialog;

/// Says what a chosen file holds before any of it is saved.
#[must_use]
pub fn confirm_import_view(s: &InklingApp, k: &Kit) -> El {
    let detail = s.pending_import.as_ref().map_or_else(String::new, |plan| {
        format!(
            "{}. Tags, folders and notes come along. Cards you already have stay as they are.",
            plan.summary()
        )
    });
    let action = Button::new("Import")
        .variant(ButtonVariant::Submit)
        .control_size(ControlSize::Regular)
        .on_press(InklingApp::confirm_import)
        .build(k)
        .key("confirm-import-btn");
    dialog("confirm-import", "Import these links?", detail, action, k)
}

/// Says what taking the last import back would remove.
#[must_use]
pub fn confirm_undo_import_view(last: &LastLinkImport, k: &Kit) -> El {
    let count = usize::try_from(last.count).unwrap_or(usize::MAX);
    let mut detail = format!(
        "{} imported from {} will be deleted.",
        count_links(count),
        last.from
    );
    if last.kept > 0 {
        detail = format!(
            "{detail} {} you renamed, wrote on, archived or filed will stay.",
            last.kept
        );
    }
    let action = Button::new("Undo import")
        .variant(ButtonVariant::Danger)
        .control_size(ControlSize::Regular)
        .on_press(InklingApp::confirm_undo_import)
        .build(k)
        .key("confirm-undo-import-btn");
    dialog(
        "confirm-undo-import",
        "Undo this import?",
        detail,
        action,
        k,
    )
}
