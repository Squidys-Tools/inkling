//! Native About Inkling panel triggered from macOS `Inkling -> About Inkling` or Help menu.

use inkling_rune_kit::{BlotTone, InklingTokens, blot_figure_el, hairline, icons};
use rune::{El, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};

use inkling_app_state::{InklingApp, SettingsTab};

/// Renders the compact About Inkling modal dialog.
#[must_use]
pub fn about_modal_view(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    col()
        .key("about-modal")
        .w(420.0)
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
                    text("About Inkling")
                        .font(inkling_rune_kit::sized(k.ty.body_medium, 17.0))
                        .color(t.ink_strong),
                )
                .child(
                    IconButton::new(&icons::CLOSE)
                        .variant(IconButtonVariant::GhostMuted)
                        .control_size(ControlSize::Regular)
                        .label("Close About Inkling")
                        .on_press(InklingApp::close_modal)
                        .build(k)
                        .key("about-close-btn"),
                ),
        )
        .child(
            col()
                .w_full()
                .items_center()
                .py(10.0)
                .gap(10.0)
                .child(blot_figure_el(
                    &s.mascot,
                    s.clock_secs,
                    64.0,
                    &t,
                    BlotTone::Theme,
                ))
                .child(
                    text("Inkling")
                        .font(inkling_rune_kit::sized(k.ty.body_medium, 21.0))
                        .color(t.ink_strong),
                )
                .child(
                    text(format!(
                        "Version {} · MIT License",
                        env!("CARGO_PKG_VERSION")
                    ))
                    .font(inkling_rune_kit::sized(k.ty.small, 12.5))
                    .color(t.muted),
                )
                .child(
                    text("Your personal library for articles, notes, quotes, books, and files.")
                        .font(inkling_rune_kit::sized(k.ty.ui, 13.0))
                        .color(t.ink_soft)
                        .wrap(),
                ),
        )
        .child(hairline(k))
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    Button::new("Open Source Licenses")
                        .variant(ButtonVariant::Ghost)
                        .control_size(ControlSize::Regular)
                        .on_press(|app: &mut InklingApp| app.open_settings(SettingsTab::OpenSource))
                        .build(k)
                        .key("about-licenses-btn"),
                )
                .child(
                    Button::new("Done")
                        .variant(ButtonVariant::Submit)
                        .control_size(ControlSize::Regular)
                        .on_press(InklingApp::close_modal)
                        .build(k)
                        .key("about-done-btn"),
                ),
        )
}
