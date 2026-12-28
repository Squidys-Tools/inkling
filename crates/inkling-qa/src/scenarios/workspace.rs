//! Workspace QA scenarios: Spaces & Inspector, Detail Reader/Editor, all 8 Settings tabs,
//! fault recovery, and responsive viewport × theme matrix.

use std::time::{Duration, Instant};

use inkling_app::state::{ModalKind, SettingsTab};
use inkling_rune_kit::InklingThemeMode;
use rune::TextEdit;

use crate::audit::{AuditReport, audit_runtime_with_peers};
use crate::driver::QaDriver;
use crate::fixtures::{FixtureKind, QaWorkspace};

use super::ScenarioResult;

pub(super) async fn scenario_spaces_and_inspector_assignment(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    drv.click_key("sidebar-new-space-btn")
        .map_err(|e| e.to_string())?;
    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &["new-space-modal", "new-space-submit-btn"],
        &[&["new-space-cancel-btn", "new-space-submit-btn"]],
    );

    drv.click_key("new-space-submit-btn")
        .map_err(|e| e.to_string())?;
    let rejected_blank = drv.rt.state.new_space.validation_error.is_some();

    drv.act(|s| {
        s.new_space.name = TextEdit::new("Architecture Research");
    });
    drv.click_key("new-space-submit-btn")
        .map_err(|e| e.to_string())?;

    let note_id = drv
        .rt
        .state
        .library
        .cards
        .iter()
        .find(|c| !c.archived)
        .map(|c| c.id.clone())
        .ok_or_else(|| "no active card in demo fixture".to_owned())?;
    let design_space_id = drv
        .rt
        .state
        .library
        .spaces
        .iter()
        .find(|sp| sp.name == "Design & Craft")
        .map(|sp| sp.id.clone())
        .ok_or_else(|| "Design & Craft space not found in demo fixture".to_owned())?;

    drv.act(|s| {
        s.open_item(note_id.clone());
        if !s.inspector.is_open() {
            s.inspector.toggle();
        }
    });
    drv.click_key(&format!("inspector-space-{design_space_id}"))
        .map_err(|e| e.to_string())?;

    tokio::time::sleep(Duration::from_millis(100)).await;
    let spaces = ws.db.list_spaces().await.map_err(|e| e.to_string())?;
    let persisted = spaces.iter().any(|sp| sp.name == "Architecture Research");

    Ok(ScenarioResult {
        name: "spaces_and_inspector_assignment".to_owned(),
        passed: audit.is_clean() && rejected_blank && persisted,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "rejected_blank={rejected_blank} persisted={persisted} total_spaces={}",
            spaces.len()
        ),
        audit,
    })
}

pub(super) async fn scenario_detail_reader_editor_and_persistence(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    let article_id = drv
        .rt
        .state
        .library
        .articles
        .keys()
        .next()
        .cloned()
        .ok_or_else(|| "no article with markdown content in demo fixture".to_owned())?;

    drv.act(|s| {
        s.open_item(article_id.clone());
        if !s.inspector.is_open() {
            s.inspector.toggle();
        }
    });
    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &[
            "detail-root",
            "detail-back-btn",
            "detail-reader-toggle",
            "detail-save-btn",
            "detail-archive-btn",
        ],
        &[&[
            "detail-reader-toggle",
            "detail-save-btn",
            "detail-archive-btn",
        ]],
    );

    drv.click_key("detail-reader-toggle")
        .map_err(|e| e.to_string())?;
    drv.act(|s| {
        s.detail_title = TextEdit::new("Tools for Quiet Thought (Revised)");
    });
    drv.click_key("detail-save-btn")
        .map_err(|e| e.to_string())?;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let updated = ws
        .db
        .get_item(&article_id)
        .await
        .map_err(|e| e.to_string())?
        .is_some_and(|item| {
            item.detail.title.as_deref() == Some("Tools for Quiet Thought (Revised)")
        });

    Ok(ScenarioResult {
        name: "detail_reader_editor_and_persistence".to_owned(),
        passed: audit.is_clean() && updated,
        duration_ms: t0.elapsed().as_millis(),
        details: format!("sqlite_updated={updated}"),
        audit,
    })
}

pub(super) async fn scenario_all_settings_tabs_themes_and_bom(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    let mut visited = 0_usize;
    let mut last_audit = AuditReport::default();
    for tab in SettingsTab::ALL {
        drv.open_modal(ModalKind::Settings(tab));
        let audit = audit_runtime_with_peers(
            &drv.rt,
            drv.viewport,
            &["settings-modal", "settings-close-btn"],
            &[&[
                "settings-tab-General",
                "settings-tab-Appearance",
                "settings-tab-Library",
                "settings-tab-Extension",
                "settings-tab-AiMcp",
                "settings-tab-Updates",
                "settings-tab-OpenSource",
                "settings-tab-About",
            ]],
        );
        if audit.is_clean() {
            visited += 1;
        }
        last_audit = audit;
    }

    drv.open_modal(ModalKind::Settings(SettingsTab::Appearance));
    drv.click_key("theme-option-LightHighContrast")
        .map_err(|e| e.to_string())?;
    let switched_hc = drv.rt.state.settings.theme == InklingThemeMode::LightHighContrast;

    Ok(ScenarioResult {
        name: "all_settings_tabs_themes_and_bom".to_owned(),
        passed: visited == SettingsTab::ALL.len() && switched_hc,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "tabs_clean={visited}/{} high_contrast={switched_hc}",
            SettingsTab::ALL.len()
        ),
        audit: last_audit,
    })
}

pub(super) async fn scenario_fault_resilience_and_error_recovery(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Fault).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &["sidebar-error-banner", "sidebar-error-dismiss"],
        &[],
    );
    drv.click_key("sidebar-error-dismiss")
        .map_err(|e| e.to_string())?;
    let dismissed = drv.rt.state.library.error_banner.is_none();

    Ok(ScenarioResult {
        name: "fault_resilience_and_error_recovery".to_owned(),
        passed: audit.is_clean() && dismissed,
        duration_ms: t0.elapsed().as_millis(),
        details: format!("error_dismissed={dismissed}"),
        audit,
    })
}

pub(super) async fn scenario_responsive_viewports_and_themes_matrix(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let mut worst_audit = AuditReport::default();
    let mut clean_cells = 0_usize;

    for viewport in [(1440.0, 900.0), (1024.0, 700.0), (760.0, 700.0)] {
        for mode in InklingThemeMode::ALL {
            let mut app = ws.load_app(rt_handle.clone()).await?;
            app.set_theme(mode);
            let drv = QaDriver::new(app, viewport);
            let audit = audit_runtime_with_peers(
                &drv.rt,
                viewport,
                &["inkling-root", "workspace-topbar", "topbar-add-btn"],
                &[&["topbar-theme-toggle", "topbar-add-btn"]],
            );
            if audit.is_clean() {
                clean_cells += 1;
            } else {
                worst_audit = audit;
            }
        }
    }

    Ok(ScenarioResult {
        name: "responsive_viewports_and_themes_matrix".to_owned(),
        passed: clean_cells == 12,
        duration_ms: t0.elapsed().as_millis(),
        details: format!("clean_matrix_cells={clean_cells}/12"),
        audit: worst_audit,
    })
}
