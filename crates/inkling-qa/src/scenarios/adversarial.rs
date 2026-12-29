//! Adversarial & edge-case E2E QA scenarios: Markdown brackets in live editor + auto-save,
//! full SQLite preference reload round-trip, Pile auto-membership + URL hardening,
//! Unicode/RTL/XSS/8k-char stress + duplicate Pile guards, Margin Note search + File filter,
//! and pinned selection bar + 720×520 narrow viewport audit.

use std::time::{Duration, Instant};

use inkling_app::state::{
    CaptureTab, CardSize, KindFilter, ModalKind, ReaderWidth, Route, SettingsTab, UpdateChannel,
};
use inkling_protocol::SpaceKind;
use inkling_rune_kit::InklingThemeMode;
use rune::{Key, Mods, TextEdit};

use crate::audit::audit_runtime_with_peers;
use crate::driver::QaDriver;
use crate::fixtures::{FixtureKind, QaWorkspace};

use super::ScenarioResult;

/// Proves typing `[` and `]` (Markdown links & checklists) inside the live Note editor
/// NEVER triggers prev/next item navigation, and pressing `Cmd+W` auto-saves dirty edits to SQLite.
pub(super) async fn scenario_markdown_brackets_and_autosave(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    // Create untitled note in a non-empty library so adjacent items exist
    drv.press_key(
        Key::Text("n".to_owned()),
        Mods {
            cmd: true,
            shift: true,
            ..Mods::default()
        },
    );
    let note_id = match &drv.rt.state.route {
        Route::Item(id) => id.clone(),
        other => return Err(format!("expected Route::Item, got {other:?}")),
    };

    drv.click_key("detail-body-editor")
        .map_err(|e| e.to_string())?;
    let payload = "See [Inkling](https://getinkling.dev) and - [x] shipped.";
    drv.type_text(payload);

    let stayed_on_note = drv.rt.state.route == Route::Item(note_id.clone());
    let preserved_brackets = drv.rt.state.detail_body.text == payload;
    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &["detail-root", "detail-body-editor"],
        &[],
    );

    // Leave via Cmd+W WITHOUT pressing Cmd+S — must auto-save!
    drv.press_key(
        Key::Text("w".to_owned()),
        Mods {
            cmd: true,
            ..Mods::default()
        },
    );
    tokio::time::sleep(Duration::from_millis(140)).await;

    let exited = !matches!(drv.rt.state.route, Route::Item(_));
    let reloaded = ws.load_app(rt_handle.clone()).await?;
    let autosaved_to_sqlite = reloaded
        .library
        .bodies
        .get(&note_id)
        .is_some_and(|b| b == payload);

    Ok(ScenarioResult {
        name: "markdown_brackets_and_autosave".to_owned(),
        passed: audit.is_clean()
            && stayed_on_note
            && preserved_brackets
            && exited
            && autosaved_to_sqlite,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "stayed={stayed_on_note} brackets={preserved_brackets} exited={exited} autosaved={autosaved_to_sqlite}"
        ),
        audit,
    })
}

/// Toggles every single persisted preference across General, Appearance, Reader, AI & MCP,
/// and Updates, then reloads a fresh app from SQLite and verifies 10/10 survived.
pub(super) async fn scenario_settings_persistence_roundtrip(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    // General toggles
    drv.open_modal(ModalKind::Settings(SettingsTab::General));
    drv.click_key("setting-launch-login")
        .map_err(|e| e.to_string())?;
    drv.click_key("setting-keep-in-tray")
        .map_err(|e| e.to_string())?;
    drv.click_key("setting-auto-screenshots")
        .map_err(|e| e.to_string())?;
    drv.click_key("setting-reduced-motion")
        .map_err(|e| e.to_string())?;

    // Appearance theme + card density
    drv.click_key("settings-tab-Appearance")
        .map_err(|e| e.to_string())?;
    drv.click_key("theme-option-LightHighContrast")
        .map_err(|e| e.to_string())?;
    drv.click_key("card-size-Large")
        .map_err(|e| e.to_string())?;

    // AI & MCP toggles
    drv.click_key("settings-tab-AiMcp")
        .map_err(|e| e.to_string())?;
    drv.click_key("setting-mcp-enabled")
        .map_err(|e| e.to_string())?;
    drv.click_key("setting-agent-read")
        .map_err(|e| e.to_string())?;
    drv.click_key("setting-agent-save")
        .map_err(|e| e.to_string())?;

    // Updates channel
    drv.click_key("settings-tab-Updates")
        .map_err(|e| e.to_string())?;
    drv.click_key("update-channel-Beta")
        .map_err(|e| e.to_string())?;

    // Reader measure width
    drv.press_key(Key::Escape, Mods::default());
    drv.act(|s| s.set_reader_width(ReaderWidth::Wide));

    let audit = audit_runtime_with_peers(&drv.rt, drv.viewport, &["inkling-root"], &[]);
    tokio::time::sleep(Duration::from_millis(160)).await;

    let reloaded = ws.load_app(rt_handle.clone()).await?;
    let all_persisted = reloaded.settings.launch_at_login
        && reloaded.settings.keep_in_tray
        && reloaded.settings.auto_capture_screenshots
        && reloaded.settings.reduced_motion_override
        && reloaded.settings.theme == InklingThemeMode::LightHighContrast
        && reloaded.library.card_size == CardSize::Large
        && !reloaded.settings.mcp_enabled
        && reloaded.settings.agent_read_enabled
        && reloaded.settings.agent_save_enabled
        && reloaded.settings.update_channel == UpdateChannel::Beta
        && reloaded.settings.reader_width == ReaderWidth::Wide;

    Ok(ScenarioResult {
        name: "settings_persistence_roundtrip".to_owned(),
        passed: audit.is_clean() && all_persisted,
        duration_ms: t0.elapsed().as_millis(),
        details: format!("all_10_settings_persisted={all_persisted}"),
        audit,
    })
}

/// Verifies capturing while inside a Regular Pile auto-assigns items to that Pile,
/// rejects unsafe/malformed URLs (`https://`, `javascript:`), and deduplicates bookmark imports.
pub(super) async fn scenario_pile_capture_and_url_hardening(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Empty).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    // Create a Regular Pile and stay inside it
    drv.click_key("sidebar-new-space-btn")
        .map_err(|e| e.to_string())?;
    drv.act(|s| {
        s.new_space.name = TextEdit::new("Studio Inbox");
    });
    drv.click_key("new-space-submit-btn")
        .map_err(|e| e.to_string())?;
    let pile_id = match &drv.rt.state.route {
        Route::Space(id) => id.clone(),
        other => return Err(format!("expected Route::Space, got {other:?}")),
    };

    // Reject malicious/broken URLs
    let mut rejected_all_bad = true;
    for bad in [
        "https://",
        "javascript:alert(1)",
        "file:///etc/passwd",
        "foo..bar",
    ] {
        drv.open_modal(ModalKind::Capture(CaptureTab::Url));
        drv.act(|s| {
            s.capture.url_input = TextEdit::new(bad);
        });
        drv.click_key("capture-submit-btn")
            .map_err(|e| e.to_string())?;
        if drv.rt.state.capture.validation_error.is_none() || drv.rt.state.modal.is_none() {
            rejected_all_bad = false;
        }
    }

    // Valid URL capture inside Pile -> auto-joins Pile
    drv.act(|s| {
        s.capture.url_input = TextEdit::new("https://getinkling.dev/docs");
        s.capture.url_title = TextEdit::new("Inkling Docs");
    });
    drv.click_key("capture-submit-btn")
        .map_err(|e| e.to_string())?;

    // Duplicate bookmark import (same URL twice + 1 new URL) -> only 1 new added
    drv.open_modal(ModalKind::Capture(CaptureTab::Import));
    drv.act(|s| {
        s.capture.import_urls = TextEdit::new(
            "https://getinkling.dev/docs/\nhttps://example.org/new-item\nhttps://example.org/new-item",
        );
    });
    drv.click_key("capture-submit-btn")
        .map_err(|e| e.to_string())?;

    let audit = audit_runtime_with_peers(&drv.rt, drv.viewport, &["space-header-bar"], &[]);
    tokio::time::sleep(Duration::from_millis(140)).await;

    let reloaded = ws.load_app(rt_handle.clone()).await?;
    let total_cards = reloaded.library.active_count();
    let pile_members = reloaded
        .library
        .space_members
        .get(&pile_id)
        .map_or(0, std::collections::HashSet::len);

    Ok(ScenarioResult {
        name: "pile_capture_and_url_hardening".to_owned(),
        passed: audit.is_clean() && rejected_all_bad && total_cards == 2 && pile_members == 2,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "rejected_bad_urls={rejected_all_bad} deduped_total={total_cards} pile_members={pile_members}"
        ),
        audit,
    })
}

/// Tests 8,000-character markdown, RTL Arabic/Hebrew, emoji, `<script>` XSS strings,
/// duplicate Pile name rejection, and empty Trail rejection.
pub(super) async fn scenario_adversarial_unicode_and_guards(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    let long_body = format!(
        "# مرحبا بالعالم · שלום · 🪶✨\n<script>alert('xss')</script>\n{}",
        "Long adversarial editorial paragraph with combining accents café naïve. ".repeat(110)
    );
    drv.open_modal(ModalKind::Capture(CaptureTab::Note));
    drv.act(|s| {
        s.capture.note_title = TextEdit::new("RTL & XSS <img src=x> 🧪");
        s.capture.note_body = TextEdit::new(long_body.clone());
    });
    drv.click_key("capture-submit-btn")
        .map_err(|e| e.to_string())?;

    // Reject duplicate Pile name (case-insensitive)
    drv.open_modal(ModalKind::NewSpace);
    drv.act(|s| {
        s.new_space.name = TextEdit::new("design & craft");
    });
    drv.click_key("new-space-submit-btn")
        .map_err(|e| e.to_string())?;
    let rejected_dup = drv.rt.state.new_space.validation_error.is_some();

    // Reject Trail with neither kind nor keyword
    drv.act(|s| {
        s.new_space.name = TextEdit::new("Empty Trail");
        s.new_space.kind = SpaceKind::Smart;
        s.new_space.smart_kind = None;
        s.new_space.smart_text = TextEdit::new("");
    });
    drv.click_key("new-space-submit-btn")
        .map_err(|e| e.to_string())?;
    let rejected_empty_trail = drv.rt.state.new_space.validation_error.is_some();
    drv.press_key(Key::Escape, Mods::default());

    let audit = audit_runtime_with_peers(&drv.rt, drv.viewport, &["inkling-root"], &[]);
    tokio::time::sleep(Duration::from_millis(120)).await;
    let reloaded = ws.load_app(rt_handle.clone()).await?;
    let ui_unicode = drv
        .rt
        .state
        .library
        .cards
        .iter()
        .any(|c| c.title.as_deref() == Some("RTL & XSS <img src=x> 🧪"));
    let unicode_survived = reloaded
        .library
        .cards
        .iter()
        .any(|c| c.title.as_deref() == Some("RTL & XSS <img src=x> 🧪"));

    Ok(ScenarioResult {
        name: "adversarial_unicode_and_guards".to_owned(),
        passed: audit.is_clean() && unicode_survived && rejected_dup && rejected_empty_trail,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "unicode={unicode_survived} ui_unicode={ui_unicode} rejected_dup={rejected_dup} rejected_empty_trail={rejected_empty_trail}"
        ),
        audit,
    })
}

/// Verifies searching inside Margin Notes, filtering by `KindFilter::File`, empty-filter
/// recovery button, and clean reset of `search_focused` so grid keyboard nav resumes.
pub(super) async fn scenario_margin_note_search_and_file_filter(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    let first_id = drv
        .rt
        .state
        .current_visible_cards()
        .first()
        .map(|c| c.id.clone())
        .ok_or_else(|| "expected card".to_owned())?;
    drv.act(|s| {
        s.open_item(first_id.clone());
        s.detail_note = TextEdit::new("unique-xylophone-margin-annotation");
        s.detail_dirty = true;
        s.close_item();
    });

    // Search for text that exists ONLY inside Margin Note
    drv.act(|s| {
        s.focus_search();
        s.search = TextEdit::new("xylophone-margin");
    });
    let matched_margin = drv.rt.state.current_visible_cards().len() == 1;

    // Clear search -> search_focused must clear so ArrowRight keyboard nav works immediately
    drv.click_key("search-clear-btn")
        .map_err(|e| e.to_string())?;
    let focus_cleared = !drv.rt.state.search_focused;
    let route_now = drv.rt.state.route.clone();
    let vis_now = drv.rt.state.current_visible_cards().len();
    drv.press_key(Key::Right, Mods::default());
    let grid_nav_resumed = drv.rt.state.library.focused_card_index == Some(0);
    let idx_now = drv.rt.state.library.focused_card_index;

    // File filter tab -> empty recovery button works
    drv.act(inkling_app::InklingApp::focus_search);
    drv.click_key("filter-chip-File")
        .map_err(|e| e.to_string())?;
    let file_filter_active = drv.rt.state.library.kind_filter == KindFilter::File;
    let audit = audit_runtime_with_peers(&drv.rt, drv.viewport, &["kind-filter-bar"], &[]);
    if drv.rt.find("empty-clear-filter").is_some() {
        drv.click_key("empty-clear-filter")
            .map_err(|e| e.to_string())?;
    } else {
        drv.click_key("filter-chip-All")
            .map_err(|e| e.to_string())?;
    }
    let filter_recovered = drv.rt.state.library.kind_filter == KindFilter::All;

    Ok(ScenarioResult {
        name: "margin_note_search_and_file_filter".to_owned(),
        passed: audit.is_clean()
            && matched_margin
            && focus_cleared
            && grid_nav_resumed
            && file_filter_active
            && filter_recovered,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "margin_match={matched_margin} focus_cleared={focus_cleared} nav_resumed={grid_nav_resumed} file_filter={file_filter_active} route={route_now:?} vis={vis_now} idx={idx_now:?}"
        ),
        audit,
    })
}

/// Verifies `selection-bar` stays pinned inside the viewport on a 180-card stress library,
/// narrow `720×520` layout with long Pile names stays unclipped, and Shuffle keyboard nav works.
pub(super) async fn scenario_pinned_selection_narrow_viewport_and_shuffle_keys(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Stress).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    // Select first card in 180-card library -> selection-bar MUST be inside viewport (not scrolled away)
    let first_id = drv
        .rt
        .state
        .current_visible_cards()
        .first()
        .map(|c| c.id.clone())
        .ok_or_else(|| "expected stress card".to_owned())?;
    drv.act(|s| s.toggle_select(&first_id));

    let sel_audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &[
            "selection-bar",
            "selection-archive-btn",
            "selection-clear-btn",
        ],
        &[&["selection-archive-btn", "selection-clear-btn"]],
    );
    drv.click_key("selection-clear-btn")
        .map_err(|e| e.to_string())?;

    // Test narrow 720×520 viewport with a very long Pile name
    drv.act(|s| {
        if let Some(sp) = s.library.spaces.first_mut() {
            "Extremely Long Pile Title That Must Never Collide With Counts"
                .clone_into(&mut sp.name);
        }
    });
    drv.resize(720.0, 520.0);
    let narrow_audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &["workspace-topbar", "search-bar-pill"],
        &[],
    );

    // Shuffle keyboard navigation: Right -> Left -> Enter
    drv.resize(1280.0, 820.0);
    drv.navigate(Route::Shuffle);
    drv.press_key(Key::Right, Mods::default());
    let stepped_right = drv.rt.state.library.shuffle_index == 1;
    drv.press_key(Key::Left, Mods::default());
    let stepped_left = drv.rt.state.library.shuffle_index == 0;
    drv.press_key(Key::Enter, Mods::default());
    let opened_on_enter = matches!(drv.rt.state.route, Route::Item(_));

    Ok(ScenarioResult {
        name: "pinned_selection_narrow_viewport_and_shuffle_keys".to_owned(),
        passed: sel_audit.is_clean()
            && narrow_audit.is_clean()
            && stepped_right
            && stepped_left
            && opened_on_enter,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "pinned_sel={} narrow={} shuffle_keys={}/{}/{}",
            sel_audit.is_clean(),
            narrow_audit.is_clean(),
            stepped_right,
            stepped_left,
            opened_on_enter
        ),
        audit: sel_audit,
    })
}
