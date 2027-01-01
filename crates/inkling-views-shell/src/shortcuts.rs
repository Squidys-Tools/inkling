//! Platform-aware Keyboard Shortcuts cheat sheet modal.

use inkling_rune_kit::{InklingTokens, hairline, icons, kbd_pill, section_eyebrow};
use rune::{El, col, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit};

use inkling_app_state::InklingApp;
use inkling_app_state::platform::format_shortcut;

const SHORTCUT_GROUPS: &[(&str, &[(&str, &str)])] = &[
    (
        "Capture",
        &[
            ("New untitled note", "cmd+shift+n"),
            ("Quick capture note", "cmd+n"),
            ("New quote", "cmd+shift+q"),
            ("Save web link", "cmd+l"),
            ("Select all cards", "cmd+a"),
            ("Move to Trash", "delete"),
        ],
    ),
    (
        "Go to",
        &[
            ("Find in library", "cmd+k"),
            ("Command palette", "cmd+shift+p"),
            ("Everything", "cmd+1"),
            ("Shuffle", "cmd+shift+s"),
            ("Trash", "cmd+9"),
            ("Previous item", "left"),
            ("Next item", "right"),
            ("Back to the last item", "alt+left"),
            ("Forward again", "alt+right"),
            ("First card", "home"),
            ("Last card", "end"),
        ],
    ),
    (
        "View",
        &[
            ("Toggle sidebar", "cmd+shift+b"),
            ("Toggle inspector", "cmd+alt+i"),
            ("Larger cards", "cmd+="),
            ("Smaller cards", "cmd+-"),
            ("Reset card density", "cmd+0"),
        ],
    ),
    (
        "App",
        &[
            ("Settings", "cmd+,"),
            ("Keyboard shortcuts", "cmd+/"),
            ("Close dialog or clear search", "esc"),
            ("Close modal or item", "cmd+w"),
        ],
    ),
];

/// Renders the Keyboard Shortcuts reference modal formatted for macOS, Windows, or Linux.
#[must_use]
pub fn shortcuts_modal_view(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let mut groups = col().w_full().gap(18.0).pb(8.0);
    for (title, entries) in SHORTCUT_GROUPS {
        let mut list = col()
            .w_full()
            .radius(10.0)
            .fill(t.sunken)
            .border(1.0, t.border)
            .clip_rounded(10.0);
        for (i, (action, spec)) in entries.iter().enumerate() {
            if i > 0 {
                list = list.child(hairline(k));
            }
            list = list.child(
                row()
                    .w_full()
                    .h(36.0)
                    .items_center()
                    .justify_between()
                    .px(12.0)
                    .child(
                        text(*action)
                            .font(inkling_rune_kit::sized(k.ty.ui, 13.0))
                            .color(t.ink),
                    )
                    .child(kbd_pill(format_shortcut(s.platform, spec), k)),
            );
        }
        groups = groups.child(
            col()
                .w_full()
                .gap(8.0)
                .child(section_eyebrow(*title, k))
                .child(list),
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
                        .control_size(ControlSize::Regular)
                        .label("Close shortcuts")
                        .on_press(InklingApp::close_modal)
                        .build(k)
                        .key("shortcuts-close-btn"),
                ),
        )
        .child(
            // Bounded by the modal's fixed `.h(520.0)`; a `max_h` parent would collapse this scroll.
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .child(groups),
        )
}
