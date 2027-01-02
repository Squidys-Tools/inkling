//! Deterministic named scenes for `--snap`, `--tree`, `--script`, and `inkling-qa`.

use inkling_app_state::{
    CaptureTab, InklingApp, ModalKind, Route, SettingsTab, UpdateNotice, UpdateStage,
    demo_library_store,
};
use inkling_protocol::{Space, SpaceColor};
use inkling_rune_kit::InklingThemeMode;

/// A named headless scene hook (`scene_name`, `setup_fn`).
pub type SceneEntry = (&'static str, fn(&mut InklingApp));

/// Named scene hooks wired into [`rune::AppSpec::scenes`] so every Inkling screen,
/// theme, and modal state can be rendered and audited headlessly in CI.
pub const SCENES: &[SceneEntry] = &[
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
        // A picture of the screen should not change from run to run.
        s.shuffle.ids = s
            .library
            .cards
            .iter()
            .filter(|c| !c.archived)
            .map(|c| c.id.clone())
            .take(20)
            .collect();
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
    ("quick-preview", |s| {
        s.library = demo_library_store();
        s.open_modal(ModalKind::QuickPreview("demo-article-1".to_owned()));
    }),
    ("capture", |s| {
        s.library = demo_library_store();
        s.open_capture(CaptureTab::Note);
    }),
    ("capture-quote", |s| {
        s.library = demo_library_store();
        s.open_capture(CaptureTab::Quote);
    }),
    ("capture-url", |s| {
        s.library = demo_library_store();
        s.open_capture(CaptureTab::Url);
    }),
    ("capture-import", |s| {
        s.library = demo_library_store();
        s.open_capture(CaptureTab::Import);
    }),
    ("new-space", |s| {
        s.library = demo_library_store();
        s.open_new_space();
    }),
    ("settings-general", |s| {
        s.library = demo_library_store();
        s.open_settings(SettingsTab::General);
    }),
    ("settings-appearance", |s| {
        s.library = demo_library_store();
        s.open_settings(SettingsTab::Appearance);
    }),
    ("settings-library", |s| {
        s.library = demo_library_store();
        s.open_settings(SettingsTab::Library);
    }),
    ("settings-extension", |s| {
        s.library = demo_library_store();
        s.settings.extension_connected = true;
        s.open_settings(SettingsTab::Extension);
    }),
    ("settings-ai-mcp", |s| {
        s.library = demo_library_store();
        s.open_settings(SettingsTab::AiMcp);
    }),
    ("settings-updates", |s| {
        s.library = demo_library_store();
        s.open_settings(SettingsTab::Updates);
    }),
    ("update-available", |s| {
        s.library = demo_library_store();
        s.settings.update = Some(sample_update(UpdateStage::Available));
    }),
    ("update-downloading", |s| {
        s.library = demo_library_store();
        s.settings.update = Some(sample_update(UpdateStage::Downloading { percent: 42 }));
        s.settings.update_missed = Some("9.0.0".to_owned());
        "Downloading v9.0.0 · 42%".clone_into(&mut s.settings.update_status);
        s.open_settings(SettingsTab::Updates);
    }),
    ("connect-browser", |s| {
        s.library = demo_library_store();
        s.pairing_request = Some("demo-request".to_owned());
    }),
    ("settings-bom", |s| {
        s.library = demo_library_store();
        s.open_settings(SettingsTab::OpenSource);
    }),
    ("settings-about", |s| {
        s.library = demo_library_store();
        s.open_settings(SettingsTab::About);
    }),
    ("about", |s| {
        s.library = demo_library_store();
        s.open_modal(ModalKind::About);
    }),
    ("shortcuts", |s| {
        s.library = demo_library_store();
        s.open_modal(ModalKind::Shortcuts);
    }),
    ("site-library", |s| {
        s.library = demo_library_store();
        s.pictures.preload_samples();
        s.set_theme(InklingThemeMode::Dark);
        s.route = Route::Everything;
        s.modal = None;
    }),
    ("site-kyotospace", |s| {
        s.library = demo_library_store();
        s.pictures.preload_samples();
        s.set_theme(InklingThemeMode::Dark);
        let members = s
            .library
            .cards
            .iter()
            .filter(|card| s.library.card_matches_needle(card, "kyoto"))
            .map(|card| card.id.clone())
            .collect();
        s.library
            .space_members
            .insert("space-kyoto".to_owned(), members);
        s.library.spaces.insert(
            0,
            Space {
                id: "space-kyoto".to_owned(),
                name: "Kyoto".to_owned(),
                color: SpaceColor::Green,
                position: 0,
                created_at: 1_765_000_000_000,
                updated_at: 1_765_000_000_000,
                item_count: None,
            },
        );
        s.navigate(Route::Space("space-kyoto".to_owned()));
    }),
    ("site-searchkyoto", |s| {
        s.library = demo_library_store();
        s.pictures.preload_samples();
        s.set_theme(InklingThemeMode::Dark);
        s.route = Route::Everything;
        s.search = rune::TextEdit::new("kyoto");
        s.search_focused = true;
        s.sync_mascot_mood();
    }),
    ("site-reader", |s| {
        s.library = demo_library_store();
        s.pictures.preload_samples();
        s.set_theme(InklingThemeMode::Dark);
        s.open_item("demo-article-1");
        s.reader_mode = true;
        if s.inspector.is_open() {
            s.inspector.toggle();
        }
    }),
    ("site-pdf", |s| {
        s.library = demo_library_store();
        s.pictures.preload_samples();
        s.pdf
            .preload_sample("samples/vector-rasterization.pdf", 600.0);
        s.set_theme(InklingThemeMode::Dark);
        s.open_item("demo-pdf-1");
        if s.sidebar.is_open() {
            s.sidebar.toggle();
        }
        if !s.inspector.is_open() {
            s.inspector.toggle();
        }
    }),
    ("site-detail", |s| {
        s.library = demo_library_store();
        s.pictures.preload_samples();
        s.set_theme(InklingThemeMode::Dark);
        s.open_item("demo-image-1");
        if s.sidebar.is_open() {
            s.sidebar.toggle();
        }
        if !s.inspector.is_open() {
            s.inspector.toggle();
        }
    }),
    ("site-quote", |s| {
        s.library = demo_library_store();
        s.set_theme(InklingThemeMode::Dark);
        s.open_item("demo-quote-1");
        if s.sidebar.is_open() {
            s.sidebar.toggle();
        }
        if !s.inspector.is_open() {
            s.inspector.toggle();
        }
    }),
    ("site-add", |s| {
        s.library = demo_library_store();
        s.pictures.preload_samples();
        s.set_theme(InklingThemeMode::Dark);
        s.navigate(Route::Space("space-design".to_owned()));
        s.open_capture(CaptureTab::Url);
    }),
];

fn sample_update(stage: UpdateStage) -> UpdateNotice {
    UpdateNotice {
        version: "9.0.0".to_owned(),
        stage,
    }
}
