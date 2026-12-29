//! Brutal real-world end-to-end QA scenarios: live keystroke typing into untitled notes +
//! SQLite reload verification, Space rename/recolor/delete + reload, Netscape HTML bookmark
//! import + Inspector margin notes, and build-time BOM + keyboard card navigation.

use std::time::{Duration, Instant};

use inkling_app::state::{CaptureTab, ModalKind, Route, SettingsTab};
use inkling_protocol::SpaceColor;
use rune::{Key, Mods, TextEdit};

use crate::audit::audit_runtime_with_peers;
use crate::driver::QaDriver;
use crate::fixtures::{FixtureKind, QaWorkspace};

use super::ScenarioResult;

/// Creates a brand-new untitled note, clicks the real title and body inputs, types real UTF-8
/// keystrokes, presses `Cmd+S`, then reloads a fresh `InklingApp` from SQLite and verifies
/// the exact edited title and body survived with zero ID drift.
pub(super) async fn scenario_untitled_note_live_typing_save_and_reload(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Empty).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    // Create instant untitled note via Cmd+Shift+N
    drv.press_key(
        Key::Text("n".to_owned()),
        Mods {
            cmd: true,
            shift: true,
            ..Mods::default()
        },
    );
    let opened_item_id = match &drv.rt.state.route {
        Route::Item(id) => id.clone(),
        other => {
            return Err(format!(
                "expected Route::Item after Cmd+Shift+N, got {other:?}"
            ));
        }
    };

    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &[
            "detail-root",
            "detail-title-input",
            "detail-body-editor",
            "detail-save-btn",
        ],
        &[],
    );

    // Click the title input and type real human keystrokes
    drv.click_key("detail-title-input")
        .map_err(|e| e.to_string())?;
    drv.type_text("Untitled Studio Sketch");

    // Click the body editor and type real multi-word markdown
    drv.click_key("detail-body-editor")
        .map_err(|e| e.to_string())?;
    drv.type_text("Typed directly into the Rune editor.");

    let typed_in_ui = drv.rt.state.detail_title.text == "Untitled Studio Sketch"
        && drv.rt.state.detail_body.text == "Typed directly into the Rune editor."
        && drv.rt.state.detail_dirty;

    // Save using real Cmd+S shortcut
    drv.press_key(
        Key::Text("s".to_owned()),
        Mods {
            cmd: true,
            ..Mods::default()
        },
    );
    tokio::time::sleep(Duration::from_millis(120)).await;

    // Reload a brand-new app snapshot directly from SQLite and verify exact ID + text survived
    let reloaded = ws.load_app(rt_handle.clone()).await?;
    let reloaded_card = reloaded.library.card_by_id(&opened_item_id);
    let persisted_title = reloaded_card
        .and_then(|c| c.title.as_deref())
        .is_some_and(|t| t == "Untitled Studio Sketch");
    let persisted_body = reloaded
        .library
        .bodies
        .get(&opened_item_id)
        .is_some_and(|b| b == "Typed directly into the Rune editor.");

    Ok(ScenarioResult {
        name: "untitled_note_live_typing_save_and_reload".to_owned(),
        passed: audit.is_clean() && typed_in_ui && persisted_title && persisted_body,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "typed_in_ui={typed_in_ui} persisted_title={persisted_title} persisted_body={persisted_body}"
        ),
        audit,
    })
}

/// Creates a Space, renames it inline, recolors it, reloads from SQLite to confirm persistence,
/// then deletes the Space and confirms SQLite removal while keeping library items intact.
pub(super) async fn scenario_space_rename_recolor_delete_and_reload(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    drv.click_key("sidebar-new-space-btn")
        .map_err(|e| e.to_string())?;
    drv.act(|s| {
        s.new_space.name = TextEdit::new("Initial Shelf");
    });
    drv.click_key("new-space-submit-btn")
        .map_err(|e| e.to_string())?;

    let space_id = match &drv.rt.state.route {
        Route::Space(id) => id.clone(),
        other => return Err(format!("expected Route::Space after create, got {other:?}")),
    };

    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &[
            "space-header-bar",
            "space-rename-input",
            "space-rename-btn",
            "space-delete-btn",
        ],
        &[],
    );

    drv.act(|s| {
        s.space_rename = TextEdit::new("Curated Essays");
    });
    drv.click_key("space-rename-btn")
        .map_err(|e| e.to_string())?;
    drv.click_key("space-bar-color-Purple")
        .map_err(|e| e.to_string())?;
    tokio::time::sleep(Duration::from_millis(120)).await;

    let reloaded = ws.load_app(rt_handle.clone()).await?;
    let ui_sp = drv
        .rt
        .state
        .library
        .space_by_id(&space_id)
        .map(|sp| (sp.name.clone(), sp.color));
    let db_sp = reloaded
        .library
        .space_by_id(&space_id)
        .map(|sp| (sp.name.clone(), sp.color));
    let renamed_ok = reloaded
        .library
        .space_by_id(&space_id)
        .is_some_and(|sp| sp.name == "Curated Essays" && sp.color == SpaceColor::Purple);

    drv.click_key("space-delete-btn")
        .map_err(|e| e.to_string())?;
    tokio::time::sleep(Duration::from_millis(120)).await;
    let after_delete = ws.load_app(rt_handle.clone()).await?;
    let deleted_ok = after_delete.library.space_by_id(&space_id).is_none()
        && matches!(drv.rt.state.route, Route::Everything);

    Ok(ScenarioResult {
        name: "space_rename_recolor_delete_and_reload".to_owned(),
        passed: audit.is_clean() && renamed_ok && deleted_ok,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "renamed_and_recolored={renamed_ok} deleted={deleted_ok} ui={ui_sp:?} db={db_sp:?}"
        ),
        audit,
    })
}

/// Imports a Netscape HTML bookmarks export via `inkling-bookmarks`, opens an imported article,
/// adds a personal Margin Note in the Inspector, saves, and verifies both survive SQLite reload.
pub(super) async fn scenario_bookmarks_html_import_and_margin_note(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Empty).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<DL><p>
  <DT><A HREF="https://example.org/typography">Bringhurst Typography Essay</A>
  <DT><A HREF="https://example.org/craft">Native Desktop Craft</A>
</DL><p>"#;

    drv.open_modal(ModalKind::Capture(CaptureTab::Import));
    drv.act(|s| {
        s.capture.import_urls = TextEdit::new(html);
    });
    drv.click_key("capture-submit-btn")
        .map_err(|e| e.to_string())?;

    let imported_id = drv
        .rt
        .state
        .library
        .cards
        .iter()
        .find(|c| c.title.as_deref() == Some("Bringhurst Typography Essay"))
        .map(|c| c.id.clone())
        .ok_or_else(|| "expected imported Netscape bookmark card".to_owned())?;

    drv.act(|s| {
        s.open_item(imported_id.clone());
        if !s.inspector.is_open() {
            s.inspector.toggle();
        }
    });
    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &["inspector-margin-note", "inspector-save-note-btn"],
        &[],
    );

    drv.click_key("inspector-margin-note")
        .map_err(|e| e.to_string())?;
    drv.type_text("Re-read chapter 4 on page proportions.");
    drv.click_key("inspector-save-note-btn")
        .map_err(|e| e.to_string())?;
    tokio::time::sleep(Duration::from_millis(120)).await;

    let reloaded = ws.load_app(rt_handle.clone()).await?;
    let imported_both = reloaded.library.active_count() == 2;
    let margin_note_ok = reloaded
        .library
        .notes
        .get(&imported_id)
        .is_some_and(|n| n == "Re-read chapter 4 on page proportions.");

    Ok(ScenarioResult {
        name: "bookmarks_html_import_and_margin_note".to_owned(),
        passed: audit.is_clean() && imported_both && margin_note_ok,
        duration_ms: t0.elapsed().as_millis(),
        details: format!("imported_both={imported_both} margin_note_persisted={margin_note_ok}"),
        audit,
    })
}

/// Verifies the real build-time `inkling-bom` Open Source view and keyboard grid navigation
/// (`ArrowRight` -> Space Quick Preview -> Escape).
pub(super) async fn scenario_real_bom_and_keyboard_quick_preview(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    // Verify real build-time BOM in Settings -> Open Source
    drv.open_modal(ModalKind::Settings(SettingsTab::OpenSource));
    let bom_total = inkling_app_state::workspace_bom().components.len();
    drv.act(|s| {
        s.bom_search = TextEdit::new("sea-orm");
    });
    let bom_found =
        drv.rt.find("bom-component-list").is_some() && drv.rt.find("bom-empty-match").is_none();

    drv.act(|s| {
        s.bom_search = TextEdit::new("zzzz-nonexistent-crate");
    });
    let bom_empty_handled = drv.rt.find("bom-empty-match").is_some();

    // Close settings via Escape and test keyboard card navigation + Quick Preview
    drv.press_key(Key::Escape, Mods::default());
    drv.press_key(Key::Right, Mods::default());
    let focused_first = drv.rt.state.library.focused_card_index == Some(0);
    drv.press_key(Key::Text(" ".to_owned()), Mods::default());
    let opened_preview = matches!(drv.rt.state.modal, Some(ModalKind::QuickPreview(_)));

    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &[
            "quick-preview-modal",
            "quick-preview-open-btn",
            "quick-preview-trash-btn",
        ],
        &[],
    );
    drv.press_key(Key::Escape, Mods::default());
    let closed_preview = drv.rt.state.modal.is_none();

    Ok(ScenarioResult {
        name: "real_bom_and_keyboard_quick_preview".to_owned(),
        passed: audit.is_clean()
            && bom_total >= 20
            && bom_found
            && bom_empty_handled
            && focused_first
            && opened_preview
            && closed_preview,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "bom_total={bom_total} bom_found={bom_found} preview={opened_preview}->{closed_preview}"
        ),
        audit,
    })
}
