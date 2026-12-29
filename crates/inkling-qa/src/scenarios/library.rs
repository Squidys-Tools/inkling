//! Library-focused QA scenarios: onboarding, search/filters, capture + SQLite write-through,
//! shuffle & trash lifecycle, and 180-card stress + native menus.

use std::time::{Duration, Instant};

use inkling_app::MENU_DESCRIPTORS;
use inkling_app::platform::{PlatformKind, format_shortcut};
use inkling_app::state::{CaptureTab, ModalKind, Route};
use inkling_protocol::CardScope;
use rune::TextEdit;

use crate::audit::audit_runtime_with_peers;
use crate::driver::QaDriver;
use crate::fixtures::{FixtureKind, QaWorkspace};

use super::ScenarioResult;

pub(super) async fn scenario_first_run_onboarding(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Empty).await?;
    let mut app = ws.load_app(rt_handle.clone()).await?;
    app.route = Route::Onboarding;
    let mut drv = QaDriver::new(app, (1280.0, 820.0));

    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &[
            "onboarding-root",
            "onboarding-demo-btn",
            "onboarding-empty-btn",
        ],
        &[&["onboarding-demo-btn", "onboarding-empty-btn"]],
    );
    drv.click_key("onboarding-demo-btn")
        .map_err(|e| e.to_string())?;
    let entered_library =
        matches!(drv.rt.state.route, Route::Everything) && drv.rt.state.library.active_count() >= 9;

    Ok(ScenarioResult {
        name: "first_run_onboarding".to_owned(),
        passed: audit.is_clean() && entered_library,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "entered_library={entered_library} active_cards={}",
            drv.rt.state.library.active_count()
        ),
        audit,
    })
}

pub(super) async fn scenario_demo_navigation_search_and_filters(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &[
            "sidebar-header",
            "nav-everything",
            "nav-shuffle",
            "nav-trash",
            "nav-settings",
            "search-bar-pill",
            "topbar-theme-toggle",
            "topbar-add-btn",
        ],
        &[
            &["nav-everything", "nav-shuffle", "nav-trash", "nav-settings"],
            &["topbar-theme-toggle", "topbar-add-btn"],
            &[
                "filter-chip-All",
                "filter-chip-Article",
                "filter-chip-Note",
                "filter-chip-Quote",
                "filter-chip-Image",
                "filter-chip-Pdf",
                "filter-chip-Book",
                "filter-chip-Video",
            ],
        ],
    );

    drv.act(|s| {
        s.focus_search();
        s.search = TextEdit::new("Bringhurst");
    });
    let matched_book = drv.rt.state.current_visible_cards().len() == 1;

    drv.act(|s| {
        s.search = TextEdit::new("zzzz-no-match-999");
    });
    let zero_matches = drv.rt.state.current_visible_cards().is_empty();
    drv.click_key("empty-clear-search")
        .map_err(|e| e.to_string())?;
    let recovered = drv.rt.state.current_visible_cards().len() >= 9;

    drv.click_key("filter-chip-Quote")
        .map_err(|e| e.to_string())?;
    let quote_only = drv.rt.state.current_visible_cards().len() == 1;

    let passed = audit.is_clean() && matched_book && zero_matches && recovered && quote_only;
    Ok(ScenarioResult {
        name: "demo_navigation_search_and_filters".to_owned(),
        passed,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "matched_book={matched_book} zero_recovery={recovered} quote_filter={quote_only}"
        ),
        audit,
    })
}

pub(super) async fn scenario_capture_validation_and_sqlite_persistence(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Empty).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1280.0, 820.0));

    drv.click_key("topbar-add-btn").map_err(|e| e.to_string())?;
    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &["capture-modal", "capture-submit-btn", "capture-cancel-btn"],
        &[
            &[
                "capture-tab-Note",
                "capture-tab-Quote",
                "capture-tab-Url",
                "capture-tab-Import",
            ],
            &["capture-cancel-btn", "capture-submit-btn"],
        ],
    );

    drv.click_key("capture-submit-btn")
        .map_err(|e| e.to_string())?;
    let caught_empty = drv.rt.state.capture.validation_error.is_some()
        && matches!(
            drv.rt.state.modal,
            Some(ModalKind::Capture(CaptureTab::Note))
        );

    drv.act(|s| {
        s.capture.note_title = TextEdit::new("Headless QA Note");
        s.capture.note_body = TextEdit::new("Verified through pure-Rust inkling-qa.");
    });
    drv.click_key("capture-submit-btn")
        .map_err(|e| e.to_string())?;

    drv.open_modal(ModalKind::Capture(CaptureTab::Quote));
    drv.act(|s| {
        s.capture.quote_text = TextEdit::new("Less, but better.");
        s.capture.quote_attribution = TextEdit::new("Dieter Rams");
    });
    drv.click_key("capture-submit-btn")
        .map_err(|e| e.to_string())?;

    drv.open_modal(ModalKind::Capture(CaptureTab::Import));
    drv.act(|s| {
        s.capture.import_urls =
            TextEdit::new("https://example.org/essay-a\nhttps://example.org/essay-b");
    });
    drv.click_key("capture-submit-btn")
        .map_err(|e| e.to_string())?;

    tokio::time::sleep(Duration::from_millis(100)).await;
    let page = ws
        .db
        .list_cards(&CardScope::Active {}, None, 20)
        .await
        .map_err(|e| e.to_string())?;
    let persisted_all = page.cards.len() == 4;

    Ok(ScenarioResult {
        name: "capture_validation_and_sqlite_persistence".to_owned(),
        passed: audit.is_clean() && caught_empty && persisted_all,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "caught_empty={caught_empty} sqlite_rows={}",
            page.cards.len()
        ),
        audit,
    })
}

pub(super) async fn scenario_multiselect_shuffle_and_trash_lifecycle(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    drv.click_key("nav-shuffle").map_err(|e| e.to_string())?;
    let shuffle_audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &[
            "shuffle-active-card",
            "shuffle-prev-btn",
            "shuffle-open-btn",
            "shuffle-trash-btn",
            "shuffle-next-btn",
        ],
        &[&[
            "shuffle-prev-btn",
            "shuffle-open-btn",
            "shuffle-trash-btn",
            "shuffle-next-btn",
        ]],
    );
    drv.click_key("shuffle-next-btn")
        .map_err(|e| e.to_string())?;
    let moved_next = drv.rt.state.library.shuffle_index == 1;

    drv.click_key("nav-trash").map_err(|e| e.to_string())?;
    let before_trash = drv.rt.state.library.trash_count();
    drv.click_key("trash-empty-btn")
        .map_err(|e| e.to_string())?;
    drv.click_key("confirm-delete-btn")
        .map_err(|e| e.to_string())?;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let db_archived = ws
        .db
        .list_cards(&CardScope::Archived {}, None, 50)
        .await
        .map_err(|e| e.to_string())?;
    let emptied = before_trash >= 1 && db_archived.cards.is_empty();

    Ok(ScenarioResult {
        name: "multiselect_shuffle_and_trash_lifecycle".to_owned(),
        passed: shuffle_audit.is_clean() && moved_next && emptied,
        duration_ms: t0.elapsed().as_millis(),
        details: format!("shuffle_next={moved_next} trash_emptied={emptied}"),
        audit: shuffle_audit,
    })
}

pub(super) async fn scenario_stress_180_cards_and_native_menus(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Stress).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let drv = QaDriver::new(app, (1440.0, 900.0));
    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &["inkling-root", "library-scroll", "workspace-topbar"],
        &[],
    );
    let mac_k = format_shortcut(PlatformKind::MacOs, "cmd+k") == "⌘K";
    let win_k = format_shortcut(PlatformKind::Windows, "cmd+k") == "Ctrl+K";
    let menus_ok = MENU_DESCRIPTORS.iter().any(|m| m.id == "app.about")
        && MENU_DESCRIPTORS.iter().any(|m| m.menu == "File")
        && MENU_DESCRIPTORS.iter().any(|m| m.menu == "Edit")
        && MENU_DESCRIPTORS.iter().any(|m| m.menu == "View")
        && MENU_DESCRIPTORS.iter().any(|m| m.menu == "Help");
    let count = drv.rt.state.library.active_count();

    Ok(ScenarioResult {
        name: "stress_180_cards_and_native_menus".to_owned(),
        passed: audit.is_clean() && count == 180 && mac_k && win_k && menus_ok,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "stress_cards={count} menus={} mac_win_shortcuts={}",
            MENU_DESCRIPTORS.len(),
            mac_k && win_k
        ),
        audit,
    })
}
