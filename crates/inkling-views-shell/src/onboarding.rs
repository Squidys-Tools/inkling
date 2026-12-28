//! First-run Welcome / Onboarding experience featuring Inkling's live Blot mascot.

use inkling_rune_kit::{BlotTone, InklingTokens, blot_figure_el};
use rune::{El, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use inkling_app_state::backend::demo_library_store;
use inkling_app_state::{CaptureTab, InklingApp, Route};

/// Renders the calm editorial first-run Welcome screen.
#[must_use]
pub fn onboarding_view(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    col()
        .key("onboarding-root")
        .w_full()
        .h_full()
        .center()
        .padding(40.0)
        .gap(18.0)
        .child(blot_figure_el(
            &s.mascot,
            s.clock_secs,
            92.0,
            &t,
            BlotTone::Theme,
        ))
        .child(
            text("Welcome to Inkling")
                .font(inkling_rune_kit::sized(k.ty.body_medium, 26.0))
                .color(t.ink_strong),
        )
        .child(
            text("Your personal library for articles, notes, quotes, books, and files.")
                .font(inkling_rune_kit::sized(k.ty.ui, 14.5))
                .color(t.muted)
                .wrap(),
        )
        .child(
            row()
                .items_center()
                .gap(10.0)
                .pt(8.0)
                .child(
                    Button::new("Try the sample library")
                        .variant(ButtonVariant::Submit)
                        .control_size(ControlSize::Large)
                        .on_press(|app: &mut InklingApp| {
                            app.library = demo_library_store();
                            app.navigate(Route::Everything);
                        })
                        .build(k)
                        .key("onboarding-demo-btn"),
                )
                .child(
                    Button::new("Start with an empty library")
                        .variant(ButtonVariant::Neutral)
                        .control_size(ControlSize::Large)
                        .on_press(|app: &mut InklingApp| {
                            app.navigate(Route::Everything);
                            app.open_capture(CaptureTab::Note);
                        })
                        .build(k)
                        .key("onboarding-empty-btn"),
                ),
        )
}
