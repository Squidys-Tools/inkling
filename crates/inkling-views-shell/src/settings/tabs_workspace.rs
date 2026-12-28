//! General, Appearance, and Local Library Settings tabs.

use std::path::Path;

use inkling_app_state::{CardSize, InklingApp, ToastNotice};
use inkling_rune_kit::{InklingThemeMode, InklingTokens, hairline, section_eyebrow, status_chip};
use rune::{El, FileDialogOptions, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::setting_toggle_row;

pub(super) fn general_tab(s: &InklingApp, k: &Kit) -> El {
    col()
        .w_full()
        .gap(14.0)
        .child(section_eyebrow("General", k))
        .child(setting_toggle_row(
            "setting-launch-login",
            "Launch Inkling at login",
            "Keep your local capture receiver ready in the background.",
            s.settings.launch_at_login,
            |app| app.settings.launch_at_login = !app.settings.launch_at_login,
            k,
        ))
        .child(setting_toggle_row(
            "setting-auto-screenshots",
            "Auto-import desktop screenshots",
            "Watch your screenshots folder and index new captures with offline OCR.",
            s.settings.auto_capture_screenshots,
            |app| app.settings.auto_capture_screenshots = !app.settings.auto_capture_screenshots,
            k,
        ))
        .child(setting_toggle_row(
            "setting-reduced-motion",
            "Reduce motion",
            "Disable spring overshoots and keep Blot steady while reading.",
            s.settings.reduced_motion_override,
            |app| app.settings.reduced_motion_override = !app.settings.reduced_motion_override,
            k,
        ))
}

pub(super) fn appearance_tab(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let mut themes = col().w_full().gap(8.0);
    for mode in InklingThemeMode::ALL {
        let active = s.settings.theme == mode;
        themes = themes.child(
            row()
                .key(format!("theme-option-{mode:?}"))
                .role("radio")
                .label(mode.label())
                .checked(active)
                .focusable(true)
                .w_full()
                .items_center()
                .justify_between()
                .px(14.0)
                .py(10.0)
                .radius(10.0)
                .fill(if active { t.accent_soft } else { t.sunken })
                .border(1.0, if active { t.accent } else { t.border })
                .on_press(move |app: &mut InklingApp| app.set_theme(mode))
                .child(
                    text(mode.label())
                        .font(inkling_rune_kit::sized(k.ty.ui_medium, 13.0))
                        .color(if active { t.accent_strong } else { t.ink }),
                )
                .child(if active {
                    status_chip("Active", t.accent_strong, t.surface, t.accent, k)
                } else {
                    el().size(0.0, 0.0)
                }),
        );
    }

    let mut density = row().items_center().gap(8.0);
    for size in [CardSize::Small, CardSize::Medium, CardSize::Large] {
        let active = s.library.card_size == size;
        density = density.child(
            row()
                .key(format!("card-size-{size:?}"))
                .role("radio")
                .label(format!("Card density {}", size.label()))
                .checked(active)
                .focusable(true)
                .px(14.0)
                .py(8.0)
                .radius(9.0)
                .fill(if active { t.accent_soft } else { t.sunken })
                .border(1.0, if active { t.accent } else { t.border })
                .on_press(move |app: &mut InklingApp| app.library.card_size = size)
                .child(
                    text(size.label())
                        .font(inkling_rune_kit::sized(k.ty.small_medium, 12.5))
                        .color(if active { t.accent_strong } else { t.ink_soft }),
                ),
        );
    }

    col()
        .w_full()
        .gap(16.0)
        .child(section_eyebrow("Theme", k))
        .child(themes)
        .child(hairline(k))
        .child(section_eyebrow("Card Density", k))
        .child(density)
}

pub(super) fn library_tab(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    col()
        .w_full()
        .gap(14.0)
        .child(section_eyebrow("Local Library", k))
        .child(
            col()
                .w_full()
                .padding(16.0)
                .gap(8.0)
                .radius(12.0)
                .fill(t.sunken)
                .border(1.0, t.border)
                .child(
                    text(s.settings.library_path_display.clone())
                        .font(inkling_rune_kit::sized(k.ty.mono, 12.0))
                        .color(t.ink_strong),
                )
                .child(
                    text(format!(
                        "{} active items · {} Spaces · {}",
                        s.library.active_count(),
                        s.library.spaces.len(),
                        s.settings.database_size_label
                    ))
                    .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                    .color(t.muted),
                )
                .child(
                    row()
                        .items_center()
                        .pt(6.0)
                        .gap(8.0)
                        .child(
                            Button::new("Export Backup…")
                                .variant(ButtonVariant::Neutral)
                                .control_size(ControlSize::Regular)
                                .on_press(|_: &mut InklingApp, tx: &mut Tx| {
                                    choose_folder(
                                        tx,
                                        "Choose where to save the backup",
                                        InklingApp::export_library_backup,
                                    );
                                })
                                .build(k)
                                .key("settings-export-backup-btn"),
                        )
                        .child(
                            Button::new("Restore Backup…")
                                .variant(ButtonVariant::Neutral)
                                .control_size(ControlSize::Regular)
                                .on_press(|_: &mut InklingApp, tx: &mut Tx| {
                                    choose_folder(
                                        tx,
                                        "Choose the backup folder to restore",
                                        InklingApp::restore_library_backup,
                                    );
                                })
                                .build(k)
                                .key("settings-restore-backup-btn"),
                        ),
                ),
        )
}

/// Asks for a folder with the system's picker, then hands it to `then`.
fn choose_folder(tx: &mut Tx, title: &str, then: fn(&mut InklingApp, &Path)) {
    let options = FileDialogOptions {
        title: title.to_owned(),
        ..FileDialogOptions::default()
    };
    tx.open_folder(
        options,
        move |app: &mut InklingApp, answer, _| match answer {
            Ok(Some(folder)) => then(app, &folder),
            Ok(None) => {}
            Err(error) => {
                app.toast = Some(ToastNotice {
                    message: error.to_string(),
                    is_error: true,
                });
            }
        },
    );
}
