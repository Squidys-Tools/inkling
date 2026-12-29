//! End-to-end QA scenarios covering desktop parity features: `>` Command Palette,
//! Undo Pile delete with membership restoration, Trash Restore-All & Delete Forever,
//! live Trail filter query editing, Detail Prev/Next + Inspector Related jump,
//! and starter sample detection & removal.

use std::time::{Duration, Instant};

use inkling_app::state::{ModalKind, Route};
use inkling_protocol::rpc::CreateNoteInput;
use inkling_protocol::{ItemKind, SpaceKind};
use inkling_rune_kit::InklingThemeMode;
use rune::{Key, Mods, TextEdit};

use crate::audit::audit_runtime_with_peers;
use crate::driver::QaDriver;
use crate::fixtures::{FixtureKind, QaWorkspace};

use super::ScenarioResult;

/// Verifies `Cmd+Shift+P` Command Palette filtering, keyboard `Enter` execution,
/// theme persistence to SQLite, and click-execution of commands.
pub(super) async fn scenario_command_palette_execution(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    // Open Command Palette via Cmd+Shift+P
    drv.press_key(
        Key::Text("p".to_owned()),
        Mods {
            cmd: true,
            shift: true,
            ..Mods::default()
        },
    );
    let palette_open = drv.rt.find("command-palette-list").is_some();
    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &["command-palette-list", "search-bar-pill"],
        &[],
    );

    // Filter to Light theme and execute with Enter
    drv.act(|s| {
        s.search = TextEdit::new("> Theme: Light");
    });
    drv.press_key(Key::Enter, Mods::default());
    tokio::time::sleep(Duration::from_millis(120)).await;

    let switched_light = drv.rt.state.settings.theme == InklingThemeMode::Light
        && drv.rt.state.search.text.is_empty();
    let reloaded = ws.load_app(rt_handle.clone()).await?;
    let persisted_light = reloaded.settings.theme == InklingThemeMode::Light;

    // Click a command directly to open New Pile modal
    drv.act(|s| {
        s.open_command_mode();
        s.search = TextEdit::new("> Create new");
    });
    drv.click_key("command-item-NewSpace")
        .map_err(|e| e.to_string())?;
    let opened_modal = matches!(drv.rt.state.modal, Some(ModalKind::NewSpace));

    Ok(ScenarioResult {
        name: "command_palette_execution".to_owned(),
        passed: audit.is_clean()
            && palette_open
            && switched_light
            && persisted_light
            && opened_modal,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "open={palette_open} light={switched_light} persisted={persisted_light} modal={opened_modal}"
        ),
        audit,
    })
}

/// Verifies deleting a Pile shows an inline Undo toast button that restores both
/// the Pile and all of its SQLite item memberships.
pub(super) async fn scenario_undo_pile_delete_and_memberships(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    let first_card_id = drv
        .rt
        .state
        .library
        .cards
        .iter()
        .find(|c| !c.archived)
        .map(|c| c.id.clone())
        .ok_or_else(|| "expected active card".to_owned())?;

    drv.click_key("sidebar-new-space-btn")
        .map_err(|e| e.to_string())?;
    drv.act(|s| {
        s.new_space.name = TextEdit::new("Undo Test Pile");
    });
    drv.click_key("new-space-submit-btn")
        .map_err(|e| e.to_string())?;

    let pile_id = match &drv.rt.state.route {
        Route::Space(id) => id.clone(),
        other => return Err(format!("expected Route::Space, got {other:?}")),
    };
    drv.act(|s| s.toggle_item_space(&pile_id, &first_card_id));
    tokio::time::sleep(Duration::from_millis(120)).await;

    // Delete the Pile -> toast must expose Undo button
    drv.click_key("space-delete-btn")
        .map_err(|e| e.to_string())?;
    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &["inkling-toast", "toast-action-btn"],
        &[],
    );
    drv.click_key("toast-action-btn")
        .map_err(|e| e.to_string())?;
    tokio::time::sleep(Duration::from_millis(140)).await;

    let reloaded = ws.load_app(rt_handle.clone()).await?;
    let pile_restored = reloaded
        .library
        .space_by_id(&pile_id)
        .is_some_and(|sp| sp.name == "Undo Test Pile");
    let member_restored = reloaded
        .library
        .space_members
        .get(&pile_id)
        .is_some_and(|m| m.contains(&first_card_id));

    Ok(ScenarioResult {
        name: "undo_pile_delete_and_memberships".to_owned(),
        passed: audit.is_clean() && pile_restored && member_restored,
        duration_ms: t0.elapsed().as_millis(),
        details: format!("pile_restored={pile_restored} member_restored={member_restored}"),
        audit,
    })
}

/// Verifies Trash `Restore all` restores every archived item and `Delete forever`
/// permanently removes an individual archived item from SQLite.
pub(super) async fn scenario_trash_restore_all_and_delete_forever(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    let extra_id = drv
        .rt
        .state
        .library
        .cards
        .iter()
        .find(|c| !c.archived)
        .map(|c| c.id.clone())
        .ok_or_else(|| "expected active card".to_owned())?;
    drv.act(|s| s.set_item_archived(&extra_id, true));
    drv.click_key("nav-trash").map_err(|e| e.to_string())?;

    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &["trash-banner", "trash-restore-all-btn", "trash-empty-btn"],
        &[&["trash-restore-all-btn", "trash-empty-btn"]],
    );
    let trash_before = drv.rt.state.library.trash_count();
    drv.click_key("trash-restore-all-btn")
        .map_err(|e| e.to_string())?;
    tokio::time::sleep(Duration::from_millis(120)).await;

    let after_restore = ws.load_app(rt_handle.clone()).await?;
    let restored_all = trash_before >= 2 && after_restore.library.trash_count() == 0;

    // Archive one item, open it in Detail, and click Delete forever
    drv.act(|s| {
        s.set_item_archived(&extra_id, true);
        s.open_item(extra_id.clone());
    });
    drv.click_key("detail-delete-forever-btn")
        .map_err(|e| e.to_string())?;
    drv.click_key("confirm-delete-btn")
        .map_err(|e| e.to_string())?;
    tokio::time::sleep(Duration::from_millis(120)).await;

    let after_delete = ws.load_app(rt_handle.clone()).await?;
    let permanently_deleted = after_delete.library.card_by_id(&extra_id).is_none();

    Ok(ScenarioResult {
        name: "trash_restore_all_and_delete_forever".to_owned(),
        passed: audit.is_clean() && restored_all && permanently_deleted,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "trash_before={trash_before} restored_all={restored_all} deleted_forever={permanently_deleted}"
        ),
        audit,
    })
}

/// Verifies creating a Trail (Smart Space), editing its filter query inline,
/// seeing live re-filtering, and confirming the updated query survives SQLite reload.
pub(super) async fn scenario_smart_trail_live_query_edit_and_reload(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    drv.click_key("sidebar-new-trail-btn")
        .map_err(|e| e.to_string())?;
    drv.act(|s| {
        s.new_space.name = TextEdit::new("Cedar Research");
        s.new_space.kind = SpaceKind::Smart;
        s.new_space.smart_kind = Some(ItemKind::Note);
    });
    drv.click_key("new-space-submit-btn")
        .map_err(|e| e.to_string())?;

    let trail_id = match &drv.rt.state.route {
        Route::Space(id) => id.clone(),
        other => return Err(format!("expected Route::Space, got {other:?}")),
    };

    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &[
            "space-smart-query-row",
            "space-query-input",
            "space-query-save-btn",
        ],
        &[],
    );

    drv.act(|s| {
        s.space_smart_query = TextEdit::new("joinery");
    });
    drv.click_key("space-query-save-btn")
        .map_err(|e| e.to_string())?;
    tokio::time::sleep(Duration::from_millis(120)).await;

    let narrowed_count = drv.rt.state.current_visible_cards().len();
    let reloaded = ws.load_app(rt_handle.clone()).await?;
    let persisted_query = reloaded
        .library
        .space_by_id(&trail_id)
        .and_then(|sp| sp.query.text.as_deref())
        .is_some_and(|q| q == "joinery");

    Ok(ScenarioResult {
        name: "smart_trail_live_query_edit_and_reload".to_owned(),
        passed: audit.is_clean() && narrowed_count == 1 && persisted_query,
        duration_ms: t0.elapsed().as_millis(),
        details: format!("narrowed_count={narrowed_count} persisted_query={persisted_query}"),
        audit,
    })
}

/// Verifies Detail header Prev/Next buttons, `Cmd+[` / `Cmd+]` shortcuts,
/// and clicking a Related item in the Inspector drawer.
pub(super) async fn scenario_detail_prev_next_and_related_jump(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Demo).await?;
    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    let visible_ids: Vec<String> = drv
        .rt
        .state
        .current_visible_cards()
        .into_iter()
        .map(|c| c.id.clone())
        .collect();
    let first_id = visible_ids
        .first()
        .cloned()
        .ok_or_else(|| "expected card 0".to_owned())?;
    let second_id = visible_ids
        .get(1)
        .cloned()
        .ok_or_else(|| "expected card 1".to_owned())?;

    drv.act(|s| {
        s.open_item(first_id.clone());
        if !s.inspector.is_open() {
            s.inspector.toggle();
        }
    });
    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &[
            "detail-back-btn",
            "detail-next-btn",
            "inspector-similar-list",
        ],
        &[],
    );

    // Click Next -> lands on second card
    drv.click_key("detail-next-btn")
        .map_err(|e| e.to_string())?;
    let moved_next = drv.rt.state.route == Route::Item(second_id);

    // Press Cmd+[ -> returns to first card
    drv.press_key(
        Key::Text("[".to_owned()),
        Mods {
            cmd: true,
            ..Mods::default()
        },
    );
    let moved_prev_cmd = drv.rt.state.route == Route::Item(first_id.clone());

    // Jump to first Related item in Inspector
    let related_target = drv
        .rt
        .state
        .similar_cards(&first_id, 4)
        .first()
        .map(|c| c.id.clone())
        .ok_or_else(|| "expected related card".to_owned())?;
    drv.click_key(&format!("inspector-similar-{related_target}"))
        .map_err(|e| e.to_string())?;
    let jumped_related = drv.rt.state.route == Route::Item(related_target);

    Ok(ScenarioResult {
        name: "detail_prev_next_and_related_jump".to_owned(),
        passed: audit.is_clean() && moved_next && moved_prev_cmd && jumped_related,
        duration_ms: t0.elapsed().as_millis(),
        details: format!(
            "next={moved_next} cmd_prev={moved_prev_cmd} related_jump={jumped_related}"
        ),
        audit,
    })
}

/// Verifies real SQLite `sample: true` items trigger `samples-banner` via `CardMetadata.sample`
/// and clicking `samples-remove-btn` permanently removes them from SQLite.
pub(super) async fn scenario_samples_banner_and_removal(
    rt_handle: &tokio::runtime::Handle,
) -> Result<ScenarioResult, String> {
    let t0 = Instant::now();
    let ws = QaWorkspace::create(FixtureKind::Empty).await?;
    ws.db
        .create_note(CreateNoteInput {
            title: Some("Starter Sample Note".to_owned()),
            body: "Welcome starter item".to_owned(),
            metadata: None,
            sample: Some(true),
        })
        .await
        .map_err(|e| format!("seed sample: {e}"))?;
    ws.db
        .create_note(CreateNoteInput {
            title: Some("Personal Note".to_owned()),
            body: "User-created item that must stay".to_owned(),
            metadata: None,
            sample: None,
        })
        .await
        .map_err(|e| format!("seed user note: {e}"))?;

    let app = ws.load_app(rt_handle.clone()).await?;
    let mut drv = QaDriver::new(app, (1440.0, 900.0));

    let detected = drv.rt.state.sample_item_count() == 1;
    let audit = audit_runtime_with_peers(
        &drv.rt,
        drv.viewport,
        &[
            "samples-banner",
            "samples-remove-btn",
            "samples-dismiss-btn",
        ],
        &[&["samples-remove-btn", "samples-dismiss-btn"]],
    );

    drv.click_key("samples-remove-btn")
        .map_err(|e| e.to_string())?;
    tokio::time::sleep(Duration::from_millis(120)).await;

    let reloaded = ws.load_app(rt_handle.clone()).await?;
    let removed_only_sample = reloaded.sample_item_count() == 0
        && reloaded.library.active_count() == 1
        && reloaded
            .library
            .cards
            .first()
            .and_then(|c| c.title.as_deref())
            == Some("Personal Note");

    Ok(ScenarioResult {
        name: "samples_banner_and_removal".to_owned(),
        passed: audit.is_clean() && detected && removed_only_sample,
        duration_ms: t0.elapsed().as_millis(),
        details: format!("detected={detected} removed_only_sample={removed_only_sample}"),
        audit,
    })
}
