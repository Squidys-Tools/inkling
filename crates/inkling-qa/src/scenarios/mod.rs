//! Human-like end-to-end pure-Rust QA journeys exercising every Inkling screen,
//! edge case, validation state, keyboard chord, visual peer layout, and SQLite write-through.

mod adversarial;
mod end_to_end;
mod library;
mod parity;
mod workspace;

use serde::{Deserialize, Serialize};

use crate::audit::AuditReport;

/// Outcome of a single scripted QA scenario.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScenarioResult {
    pub name: String,
    pub passed: bool,
    pub duration_ms: u128,
    pub details: String,
    pub audit: AuditReport,
}

/// Aggregated report for the full pure-Rust QA suite.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuiteReport {
    pub passed: usize,
    pub failed: usize,
    pub scenarios: Vec<ScenarioResult>,
}

impl SuiteReport {
    /// Returns `true` when every scenario passed with zero error findings.
    #[must_use]
    pub fn all_passed(&self) -> bool {
        self.failed == 0 && self.scenarios.iter().all(|s| s.passed)
    }
}

/// Runs all 26 human-like and adversarial E2E QA scenarios against real temp SQLite libraries and `rune::Runtime`.
pub async fn run_full_suite() -> Result<SuiteReport, String> {
    let rt_handle = tokio::runtime::Handle::current();
    let mut scenarios = Vec::with_capacity(26);
    scenarios.extend(run_library_scenarios(&rt_handle).await?);
    scenarios.extend(run_workspace_scenarios(&rt_handle).await?);
    scenarios.extend(run_end_to_end_scenarios(&rt_handle).await?);
    scenarios.extend(run_parity_scenarios(&rt_handle).await?);
    scenarios.extend(run_adversarial_scenarios(&rt_handle).await?);

    let passed = scenarios.iter().filter(|s| s.passed).count();
    let failed = scenarios.len() - passed;
    Ok(SuiteReport {
        passed,
        failed,
        scenarios,
    })
}

async fn run_library_scenarios(
    rt_handle: &tokio::runtime::Handle,
) -> Result<Vec<ScenarioResult>, String> {
    Ok(vec![
        Box::pin(library::scenario_first_run_onboarding(rt_handle)).await?,
        Box::pin(library::scenario_demo_navigation_search_and_filters(
            rt_handle,
        ))
        .await?,
        Box::pin(library::scenario_capture_validation_and_sqlite_persistence(
            rt_handle,
        ))
        .await?,
        Box::pin(library::scenario_multiselect_shuffle_and_trash_lifecycle(
            rt_handle,
        ))
        .await?,
        Box::pin(library::scenario_stress_180_cards_and_native_menus(
            rt_handle,
        ))
        .await?,
    ])
}

async fn run_workspace_scenarios(
    rt_handle: &tokio::runtime::Handle,
) -> Result<Vec<ScenarioResult>, String> {
    Ok(vec![
        Box::pin(workspace::scenario_spaces_and_inspector_assignment(
            rt_handle,
        ))
        .await?,
        Box::pin(workspace::scenario_detail_reader_editor_and_persistence(
            rt_handle,
        ))
        .await?,
        Box::pin(workspace::scenario_all_settings_tabs_themes_and_bom(
            rt_handle,
        ))
        .await?,
        Box::pin(workspace::scenario_fault_resilience_and_error_recovery(
            rt_handle,
        ))
        .await?,
        Box::pin(workspace::scenario_responsive_viewports_and_themes_matrix(
            rt_handle,
        ))
        .await?,
    ])
}

async fn run_end_to_end_scenarios(
    rt_handle: &tokio::runtime::Handle,
) -> Result<Vec<ScenarioResult>, String> {
    Ok(vec![
        Box::pin(end_to_end::scenario_untitled_note_live_typing_save_and_reload(rt_handle)).await?,
        Box::pin(end_to_end::scenario_space_rename_recolor_delete_and_reload(
            rt_handle,
        ))
        .await?,
        Box::pin(end_to_end::scenario_bookmarks_html_import_and_margin_note(
            rt_handle,
        ))
        .await?,
        Box::pin(end_to_end::scenario_real_bom_and_keyboard_quick_preview(
            rt_handle,
        ))
        .await?,
    ])
}

async fn run_parity_scenarios(
    rt_handle: &tokio::runtime::Handle,
) -> Result<Vec<ScenarioResult>, String> {
    Ok(vec![
        Box::pin(parity::scenario_command_palette_execution(rt_handle)).await?,
        Box::pin(parity::scenario_undo_pile_delete_and_memberships(rt_handle)).await?,
        Box::pin(parity::scenario_trash_restore_all_and_delete_forever(
            rt_handle,
        ))
        .await?,
        Box::pin(parity::scenario_smart_trail_live_query_edit_and_reload(
            rt_handle,
        ))
        .await?,
        Box::pin(parity::scenario_detail_prev_next_and_related_jump(
            rt_handle,
        ))
        .await?,
        Box::pin(parity::scenario_samples_banner_and_removal(rt_handle)).await?,
    ])
}

async fn run_adversarial_scenarios(
    rt_handle: &tokio::runtime::Handle,
) -> Result<Vec<ScenarioResult>, String> {
    Ok(vec![
        Box::pin(adversarial::scenario_markdown_brackets_and_autosave(
            rt_handle,
        ))
        .await?,
        Box::pin(adversarial::scenario_settings_persistence_roundtrip(
            rt_handle,
        ))
        .await?,
        Box::pin(adversarial::scenario_pile_capture_and_url_hardening(
            rt_handle,
        ))
        .await?,
        Box::pin(adversarial::scenario_adversarial_unicode_and_guards(
            rt_handle,
        ))
        .await?,
        Box::pin(adversarial::scenario_margin_note_search_and_file_filter(
            rt_handle,
        ))
        .await?,
        Box::pin(
            adversarial::scenario_pinned_selection_narrow_viewport_and_shuffle_keys(rt_handle),
        )
        .await?,
    ])
}
