//! Platform-aware Keyboard Shortcuts cheat sheet modal.

use inkling_rune_kit::{InklingTokens, hairline, icons, kbd_pill};
use rune::{El, col, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit};

use inkling_app_state::InklingApp;
use inkling_app_state::platform::format_shortcut;

const SHORTCUTS: &[(&str, &str)] = &[
    ("Find in library", "cmd+k"),
    ("New note", "cmd+n"),
    ("New quote", "cmd+shift+q"),
    ("Save web link", "cmd+l"),
    ("Toggle sidebar", "cmd+shift+b"),
    ("Toggle inspector", "cmd+alt+i"),
    ("Everything", "cmd+1"),
    ("Shuffle", "cmd+2"),
    ("Trash", "cmd+9"),
    ("Larger cards", "cmd+="),
    ("Smaller cards", "cmd+-"),
    ("Reset card density", "cmd+0"),
    ("Settings", "cmd+,"),
    ("Keyboard shortcuts", "cmd+/"),
    ("Close modal / clear", "esc"),
];

/// Renders the Keyboard Shortcuts reference modal formatted for macOS, Windows, or Linux.
#[must_use]
pub fn shortcuts_modal_view(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let mut rows = col().w_full().gap(6.0);
    for (action, spec) in SHORTCUTS {
        rows = rows.child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .px(10.0)
                .py(6.0)
                .radius(8.0)
                .fill(t.sunken)
                .child(
                    text(*action)
                        .font(inkling_rune_kit::sized(k.ty.ui, 13.0))
                        .color(t.ink_soft),
                )
                .child(kbd_pill(format_shortcut(s.platform, spec), k)),
        );
    }

    col()
        .key("shortcuts-modal")
        .w(460.0)
        .h(520.0)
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
                .child(
                    text("Keyboard Shortcuts")
                        .font(inkling_rune_kit::sized(k.ty.body_medium, 17.0))
                        .color(t.ink_strong),
                )
                .child(
                    IconButton::new(&icons::CLOSE)
                        .variant(IconButtonVariant::GhostMuted)
                        .control_size(ControlSize::Small)
                        .label("Close shortcuts")
                        .on_press(InklingApp::close_modal)
                        .build(k)
                        .key("shortcuts-close-btn"),
                ),
        )
        .child(hairline(k))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .child(rows),
        )
}
