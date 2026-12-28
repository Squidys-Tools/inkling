//! Deterministic named scenes for `--snap`, `--tree`, `--script`, and `inkling-qa`.

use inkling_app_state::{
    CaptureTab, InklingApp, ModalKind, Route, SettingsTab, demo_library_store,
};
use inkling_rune_kit::InklingThemeMode;

/// Named scene hooks wired into [`rune::AppSpec::scenes`] so every Inkling screen,
/// theme, and modal state can be rendered and audited headlessly in CI.
#[allow(clippy::type_complexity)]
pub const SCENES: &[(&str, fn(&mut InklingApp))] = &[
    ("demo", |s| {
        s.library = demo_library_store();
        s.route = Route::Everything;
        s.modal = None;
    }),
    ("light", |s| {
        s.library = demo_library_store();
        s.set_theme(InklingThemeMode::Light);
        s.route = Route::Everything;
        s.modal = None;
    }),
    ("high-contrast-dark", |s| {
        s.library = demo_library_store();
        s.set_theme(InklingThemeMode::DarkHighContrast);
        s.route = Route::Everything;
    }),
    ("high-contrast-light", |s| {
        s.library = demo_library_store();
        s.set_theme(InklingThemeMode::LightHighContrast);
        s.route = Route::Everything;
    }),
    ("empty", |s| {
        *s = InklingApp::new_empty();
    }),
    ("onboarding", |s| {
        *s = InklingApp::new_empty();
        s.route = Route::Onboarding;
    }),
    ("space", |s| {
        s.library = demo_library_store();
        s.navigate(Route::Space("space-design".to_owned()));
    }),
    ("shuffle", |s| {
        s.library = demo_library_store();
        s.navigate(Route::Shuffle);
    }),
    ("trash", |s| {
        s.library = demo_library_store();
        s.navigate(Route::Trash);
    }),
    ("detail-article", |s| {
        s.library = demo_library_store();
        s.open_item("demo-article-1");
        if !s.inspector.is_open() {
            s.inspector.toggle();
        }
    }),
    ("detail-note", |s| {
        s.library = demo_library_store();
        s.open_item("demo-note-1");
        if !s.inspector.is_open() {
            s.inspector.toggle();
        }
    }),
    ("capture", |s| {
        s.library = demo_library_store();
        s.open_capture(CaptureTab::Note);
    }),
    ("new-space", |s| {
        s.library = demo_library_store();
        s.open_new_space();
    }),
    ("settings-appearance", |s| {
        s.library = demo_library_store();
        s.open_settings(SettingsTab::Appearance);
    }),
    ("settings-bom", |s| {
        s.library = demo_library_store();
        s.open_settings(SettingsTab::OpenSource);
    }),
    ("about", |s| {
        s.library = demo_library_store();
        s.open_modal(ModalKind::About);
    }),
    ("shortcuts", |s| {
        s.library = demo_library_store();
        s.open_modal(ModalKind::Shortcuts);
    }),
];
