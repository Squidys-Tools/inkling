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
            "Open Inkling when you sign in, so browser saves have somewhere to go.",
            s.settings.launch_at_login,
            InklingApp::toggle_launch_at_login,
            k,
        ))
        .child(setting_toggle_row(
            "setting-keep-in-tray",
            "Keep running in the tray",
            "Closing the window leaves Inkling running, so browser saves still arrive.",
            s.settings.keep_in_tray,
            InklingApp::toggle_keep_in_tray,
            k,
        ))
        .child(setting_toggle_row(
            "setting-auto-screenshots",
            "Auto-import desktop screenshots",
            "Watch your screenshots folder and index new captures with offline OCR.",
            s.settings.auto_capture_screenshots,
            InklingApp::toggle_auto_screenshots,
            k,
        ))
        .child(setting_toggle_row(
            "setting-reduced-motion",
            "Reduce motion",
            "Turn off springy transitions and keep the mascot still.",
            s.settings.reduced_motion_override,
            InklingApp::toggle_reduced_motion,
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
                .h(44.0)
                .px(16.0)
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

    let mut density = row()
        .w(320.0)
        .items_center()
        .gap(2.0)
        .padding(3.0)
        .radius(10.0)
        .fill(t.sunken)
        .border(1.0, t.border);
    for size in [CardSize::Small, CardSize::Medium, CardSize::Large] {
        let active = s.library.card_size == size;
        density = density.child(
            row()
                .key(format!("card-size-{size:?}"))
                .role("radio")
                .label(format!("Card density {}", size.label()))
                .checked(active)
                .focusable(true)
                .grow(1.0)
                .h(30.0)
                .center()
                .radius(7.0)
                .fill(if active {
                    t.raised
                } else {
                    rune::Color::TRANSPARENT
                })
                .border(
                    1.0,
                    if active {
                        t.border_strong
                    } else {
                        rune::Color::TRANSPARENT
                    },
                )
                .on_press(move |app: &mut InklingApp| app.set_card_size(size))
                .child(
                    text(size.label())
                        .font(if active {
                            inkling_rune_kit::sized(k.ty.small_medium, 12.5)
                        } else {
                            inkling_rune_kit::sized(k.ty.small, 12.5)
                        })
                        .color(if active { t.ink_strong } else { t.muted }),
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
    let breakdown = s.kind_breakdown();
    let total = s.library.active_count().max(1);

    let mut bar = row()
        .key("library-kind-bar")
        .w_full()
        .h(8.0)
        .radius(4.0)
        .clip_rounded(4.0)
        .gap(2.0)
        .fill(t.border);
    let mut legend = col().key("library-kind-legend").w_full().gap(6.0);
    for (kind, count) in &breakdown {
        let color = t.kind.for_kind(*kind);
        #[allow(clippy::cast_precision_loss)]
        let weight = (*count as f32 / total as f32).max(0.05);
        bar = bar.child(el().h(8.0).grow(weight).fill(color));
        legend = legend.child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .child(el().size(8.0, 8.0).radius(4.0).fill(color))
                        .child(
                            text(kind.as_str())
                                .font(inkling_rune_kit::sized(k.ty.small_medium, 12.0))
                                .color(t.ink_soft),
                        ),
                )
                .child(
                    text(format!("{count}"))
                        .font(inkling_rune_kit::sized(k.ty.mono, 11.5))
                        .color(t.muted),
                ),
        );
    }

    let mut content = col()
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
                        "{} active items · {} Piles and Trails · {}",
                        s.library.active_count(),
                        s.library.spaces.len(),
                        s.settings.database_size_label
                    ))
                    .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                    .color(t.muted),
                )
                .child(backup_buttons(s, k)),
        )
        .child(hairline(k))
        .child(section_eyebrow("Import from another app", k))
        .child(import_section(s, k));

    if !breakdown.is_empty() {
        content = content
            .child(hairline(k))
            .child(section_eyebrow("Content Breakdown", k))
            .child(
                col()
                    .w_full()
                    .padding(16.0)
                    .gap(12.0)
                    .radius(12.0)
                    .fill(t.sunken)
                    .border(1.0, t.border)
                    .child(bar)
                    .child(legend),
            );
    }

    content
}

fn backup_buttons(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let mut buttons = row()
        .items_center()
        .pt(6.0)
        .gap(8.0)
        .child(
            Button::new("Export Backup…")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Regular)
                .on_press(|_: &mut InklingApp, tx: &mut Tx| {
                    choose_export_folder(tx);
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
        );
    // The demo has no folder to show.
    if s.persistence.is_some() {
        buttons = buttons.child(
            Button::new("Show in Folder")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Regular)
                .on_press(|app: &mut InklingApp, tx: &mut Tx| {
                    if let Err(error) = tx.reveal_path(&app.settings.library_path_display) {
                        app.toast = Some(ToastNotice::error(error.to_string()));
                    }
                })
                .build(k)
                .key("settings-show-library-btn"),
        );
    }
    if let Some(log) = s.settings.log_file.clone() {
        buttons = buttons.child(
            Button::new("Show Log")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Regular)
                .on_press(move |app: &mut InklingApp, tx: &mut Tx| {
                    if let Err(error) = tx.reveal_path(&log) {
                        app.toast = Some(ToastNotice::error(error.to_string()));
                    }
                })
                .build(k)
                .key("settings-show-log-btn"),
        );
    }

    let mut actions = col().w_full().gap(6.0).child(buttons);
    if let Some(label) = &s.settings.last_backup_label {
        actions = actions.child(
            text(label.clone())
                .font(inkling_rune_kit::sized(k.ty.small, 12.0))
                .color(t.muted),
        );
    }
    actions
}

fn import_section(s: &InklingApp, k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    let note = |words: String| {
        text(words)
            .font(inkling_rune_kit::sized(k.ty.small, 12.0))
            .color(t.muted)
            .wrap()
    };
    let mut section = col()
        .w_full()
        .padding(16.0)
        .gap(10.0)
        .radius(12.0)
        .fill(t.sunken)
        .border(1.0, t.border)
        .child(note(
            "Bring in bookmarks exported from a browser, Pocket, Raindrop, Instapaper or Readwise."
                .to_owned(),
        ))
        .child(
            row().child(
                Button::new("Choose a File…")
                    .variant(ButtonVariant::Neutral)
                    .control_size(ControlSize::Regular)
                    .on_press(|_: &mut InklingApp, tx: &mut Tx| {
                        choose_bookmarks_file(tx);
                    })
                    .build(k)
                    .key("settings-import-file-btn"),
            ),
        );
    if let Some(label) = s.last_import_label() {
        section = section.child(hairline(k)).child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(10.0)
                .child(note(label))
                .child(
                    Button::new("Undo Import…")
                        .variant(ButtonVariant::Neutral)
                        .control_size(ControlSize::Regular)
                        .on_press(InklingApp::ask_to_undo_import)
                        .build(k)
                        .key("settings-undo-import-btn"),
                ),
        );
    }
    section
}

/// Asks for another app's export, then shows what is in it.
pub(crate) fn choose_bookmarks_file(tx: &mut Tx) {
    let kinds = ["html", "htm", "csv", "txt", "md"];
    let options = FileDialogOptions {
        title: "Choose a bookmarks file to import".to_owned(),
        filters: vec![(
            "Bookmark exports".to_owned(),
            kinds.map(str::to_owned).to_vec(),
        )],
        ..FileDialogOptions::default()
    };
    tx.open_file(options, |app: &mut InklingApp, answer, _| match answer {
        Ok(Some(file)) => app.review_import_file(&file),
        Ok(None) => {}
        Err(error) => app.toast = Some(ToastNotice::error(error.to_string())),
    });
}

/// Asks where to save a backup, then writes it.
pub(crate) fn choose_export_folder(tx: &mut Tx) {
    choose_folder(
        tx,
        "Choose where to save the backup",
        InklingApp::export_library_backup,
    );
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
            Err(error) => app.toast = Some(ToastNotice::error(error.to_string())),
        },
    );
}
