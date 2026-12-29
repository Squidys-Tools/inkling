//! Single-threaded UI actor owning the `!Send` Rune [`QaDriver`] and isolated [`QaWorkspace`].

use std::path::PathBuf;

use inkling_app::state::{CaptureTab, ModalKind, Route, SettingsTab};
use inkling_protocol::CardScope;
use inkling_rune_kit::InklingThemeMode;
use rmcp::ErrorData as McpError;
use rune::{Key, Mods};
use tokio::sync::{mpsc, oneshot};

use crate::audit::{audit_png_file, audit_runtime};
use crate::driver::QaDriver;
use crate::fixtures::{FixtureKind, QaWorkspace};
use crate::scenarios::run_full_suite;

use super::params::{
    AdvanceParams, ChaosParams, DragParams, KeyTargetParams, LiveSnapParams, MenuIdParams,
    NavigateParams, PointParams, PressKeyParams, ResizeParams, RoleTargetParams, ScrollParams,
    SetThemeParams, StartSessionParams, TypeTextParams,
};

pub(super) struct LiveSession {
    pub workspace: QaWorkspace,
    pub driver: QaDriver,
}

pub(super) enum ActorCmd {
    StartSession(StartSessionParams),
    Hover(PointParams),
    Click(PointParams),
    RightClick(PointParams),
    Drag(DragParams),
    ClickKey(KeyTargetParams),
    ClickRole(RoleTargetParams),
    TypeText(TypeTextParams),
    PressKey(PressKeyParams),
    Scroll(ScrollParams),
    Resize(ResizeParams),
    AdvanceTime(AdvanceParams),
    TriggerMenu(MenuIdParams),
    Navigate(NavigateParams),
    SetTheme(SetThemeParams),
    InjectChaos(ChaosParams),
    SnapshotPng(LiveSnapParams),
    InspectState,
    Audit,
    GetA11y,
    RunSuite,
}

pub(super) struct ActorRequest {
    pub cmd: ActorCmd,
    pub reply: oneshot::Sender<Result<String, McpError>>,
}

pub(super) fn spawn_ui_actor() -> mpsc::UnboundedSender<ActorRequest> {
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<ActorRequest>();
    std::thread::Builder::new()
        .name("inkling-qa-ui-actor".to_owned())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("qa ui actor tokio runtime");
            rt.block_on(async move {
                let mut session: Option<LiveSession> = None;
                while let Some(req) = cmd_rx.recv().await {
                    let res = Box::pin(handle_actor_cmd(&mut session, req.cmd)).await;
                    let _ = req.reply.send(res);
                }
            });
        })
        .expect("spawn inkling-qa-ui-actor thread");
    cmd_tx
}

fn parse_key(name: &str) -> Key {
    match name.trim() {
        "Escape" | "Esc" => Key::Escape,
        "Enter" | "Return" => Key::Enter,
        "Tab" => Key::Tab,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "ArrowUp" | "Up" => Key::Up,
        "ArrowDown" | "Down" => Key::Down,
        "ArrowLeft" | "Left" => Key::Left,
        "ArrowRight" | "Right" => Key::Right,
        "Home" => Key::Home,
        "End" => Key::End,
        "Space" | " " => Key::Text(" ".into()),
        other => Key::Text(other.to_owned()),
    }
}

fn require_session(session: &mut Option<LiveSession>) -> Result<&mut LiveSession, McpError> {
    session.as_mut().ok_or_else(|| {
        McpError::invalid_params("no active QA session — call qa_start_session first", None)
    })
}

async fn handle_actor_cmd(
    session: &mut Option<LiveSession>,
    cmd: ActorCmd,
) -> Result<String, McpError> {
    match cmd {
        ActorCmd::StartSession(params) => Box::pin(start_session_cmd(session, params)).await,
        ActorCmd::Hover(_)
        | ActorCmd::Click(_)
        | ActorCmd::RightClick(_)
        | ActorCmd::Drag(_)
        | ActorCmd::ClickKey(_)
        | ActorCmd::ClickRole(_)
        | ActorCmd::TypeText(_)
        | ActorCmd::PressKey(_)
        | ActorCmd::Scroll(_)
        | ActorCmd::Resize(_)
        | ActorCmd::AdvanceTime(_) => handle_input_cmd(session, cmd),
        ActorCmd::TriggerMenu(p) => trigger_menu_cmd(session, &p.menu_id),
        ActorCmd::Navigate(p) => navigate_cmd(session, &p.target),
        ActorCmd::SetTheme(p) => set_theme_cmd(session, &p.theme),
        ActorCmd::InjectChaos(p) => inject_chaos_cmd(session, p),
        ActorCmd::SnapshotPng(p) => snapshot_png_cmd(session, &p.png_path),
        ActorCmd::InspectState => inspect_state_cmd(session).await,
        ActorCmd::Audit => {
            let sess = require_session(session)?;
            let report = audit_runtime(&sess.driver.rt, sess.driver.viewport, &["inkling-root"]);
            serde_json::to_string_pretty(&report)
                .map_err(|e| McpError::internal_error(e.to_string(), None))
        }
        ActorCmd::GetA11y => {
            let sess = require_session(session)?;
            Ok(sess.driver.a11y_json())
        }
        ActorCmd::RunSuite => {
            let report = Box::pin(run_full_suite())
                .await
                .map_err(|e| McpError::internal_error(e, None))?;
            serde_json::to_string_pretty(&report)
                .map_err(|e| McpError::internal_error(e.to_string(), None))
        }
    }
}

async fn start_session_cmd(
    session: &mut Option<LiveSession>,
    params: StartSessionParams,
) -> Result<String, McpError> {
    let kind = FixtureKind::parse(&params.fixture).unwrap_or(FixtureKind::Demo);
    let ws = QaWorkspace::create(kind)
        .await
        .map_err(|e| McpError::internal_error(e, None))?;
    let app = ws
        .load_app(tokio::runtime::Handle::current())
        .await
        .map_err(|e| McpError::internal_error(e, None))?;
    let viewport = (
        params.width.unwrap_or(1440.0),
        params.height.unwrap_or(900.0),
    );
    let driver = QaDriver::new(app, viewport);
    let summary = format!(
        "Started free-form Inkling QA session (fixture={kind:?}, viewport={}x{}, cards={}, spaces={})",
        viewport.0,
        viewport.1,
        driver.rt.state.library.active_count(),
        driver.rt.state.library.spaces.len()
    );
    *session = Some(LiveSession {
        workspace: ws,
        driver,
    });
    Ok(summary)
}

fn handle_input_cmd(session: &mut Option<LiveSession>, cmd: ActorCmd) -> Result<String, McpError> {
    let sess = require_session(session)?;
    match cmd {
        ActorCmd::Hover(p) => {
            sess.driver.hover(p.x, p.y);
            let hit = sess.driver.rt.element_at(p.x, p.y);
            Ok(format!("Hovered ({}, {}); element_at={hit:?}", p.x, p.y))
        }
        ActorCmd::Click(p) => {
            sess.driver.click(p.x, p.y);
            Ok(format!(
                "Clicked ({}, {}); route={:?}, modal={:?}",
                p.x, p.y, sess.driver.rt.state.route, sess.driver.rt.state.modal
            ))
        }
        ActorCmd::RightClick(p) => {
            sess.driver.right_click(p.x, p.y);
            Ok(format!("Right-clicked ({}, {})", p.x, p.y))
        }
        ActorCmd::Drag(p) => {
            sess.driver.drag(
                (p.from_x, p.from_y),
                (p.to_x, p.to_y),
                p.steps.unwrap_or(10),
            );
            Ok(format!(
                "Dragged ({},{}) -> ({},{}); sidebar_w={:.1}",
                p.from_x,
                p.from_y,
                p.to_x,
                p.to_y,
                sess.driver.rt.state.sidebar.width()
            ))
        }
        ActorCmd::ClickKey(p) => {
            sess.driver
                .click_key(&p.key)
                .map_err(|e| McpError::invalid_params(e.to_string(), None))?;
            Ok(format!(
                "Clicked `{}`; route={:?}, modal={:?}",
                p.key, sess.driver.rt.state.route, sess.driver.rt.state.modal
            ))
        }
        ActorCmd::ClickRole(p) => {
            sess.driver
                .click_role(&p.role, &p.name)
                .map_err(|e| McpError::invalid_params(e.to_string(), None))?;
            Ok(format!(
                "Clicked role={} name={}; route={:?}, modal={:?}",
                p.role, p.name, sess.driver.rt.state.route, sess.driver.rt.state.modal
            ))
        }
        ActorCmd::TypeText(p) => {
            sess.driver.type_text(&p.text);
            Ok(format!("Typed {} chars", p.text.chars().count()))
        }
        ActorCmd::PressKey(p) => {
            let mods = Mods {
                cmd: p.cmd.unwrap_or(false),
                shift: p.shift.unwrap_or(false),
                alt: p.alt.unwrap_or(false),
                ctrl: p.ctrl.unwrap_or(false),
                ..Mods::default()
            };
            sess.driver.press_key(parse_key(&p.key), mods);
            Ok(format!(
                "Pressed {}; route={:?}, modal={:?}, sidebar_open={}",
                p.key,
                sess.driver.rt.state.route,
                sess.driver.rt.state.modal,
                sess.driver.rt.state.sidebar.is_open()
            ))
        }
        ActorCmd::Scroll(p) => {
            sess.driver.scroll(p.x, p.y, p.dx.unwrap_or(0.0), p.dy);
            Ok(format!(
                "Scrolled ({}, {}) by ({}, {})",
                p.x,
                p.y,
                p.dx.unwrap_or(0.0),
                p.dy
            ))
        }
        ActorCmd::Resize(p) => {
            sess.driver.resize(p.width, p.height);
            Ok(format!("Resized window to {}x{}", p.width, p.height))
        }
        ActorCmd::AdvanceTime(p) => {
            sess.driver.advance_time(p.seconds, p.frames.unwrap_or(10));
            Ok(format!(
                "Advanced clock to {:.2}s",
                sess.driver.rt.state.clock_secs
            ))
        }
        _ => unreachable!("non-input command routed to handle_input_cmd"),
    }
}

fn set_theme_cmd(session: &mut Option<LiveSession>, theme: &str) -> Result<String, McpError> {
    let sess = require_session(session)?;
    let mode = match theme.trim().to_ascii_lowercase().as_str() {
        "light" => InklingThemeMode::Light,
        "dark-hc" => InklingThemeMode::DarkHighContrast,
        "light-hc" => InklingThemeMode::LightHighContrast,
        _ => InklingThemeMode::Dark,
    };
    sess.driver.set_theme(mode);
    Ok(format!("Switched theme to {}", mode.label()))
}

fn inject_chaos_cmd(session: &mut Option<LiveSession>, p: ChaosParams) -> Result<String, McpError> {
    let sess = require_session(session)?;
    sess.driver.act(|s| {
        s.library.error_banner = p.error_banner;
        if let Some(jobs) = p.active_jobs {
            s.library.active_jobs = jobs;
        }
        s.sync_mascot_mood();
    });
    Ok("Updated live chaos state and synced Blot mood.".to_owned())
}

fn snapshot_png_cmd(session: &mut Option<LiveSession>, png_path: &str) -> Result<String, McpError> {
    let sess = require_session(session)?;
    let path = PathBuf::from(png_path);
    sess.driver
        .render_live_png(&path)
        .map_err(|e| McpError::internal_error(e.to_string(), None))?;
    let expect_dark = sess.driver.rt.state.settings.theme.is_dark();
    let audit =
        audit_png_file(&path, expect_dark).map_err(|e| McpError::internal_error(e, None))?;
    let json = serde_json::to_string_pretty(&audit)
        .map_err(|e| McpError::internal_error(e.to_string(), None))?;
    Ok(format!("Rendered live state to {}\n{json}", path.display()))
}

fn trigger_menu_cmd(session: &mut Option<LiveSession>, menu_id: &str) -> Result<String, McpError> {
    let sess = require_session(session)?;
    match menu_id {
        "app.about" => sess.driver.open_modal(ModalKind::About),
        "app.updates" => sess
            .driver
            .open_modal(ModalKind::Settings(SettingsTab::Updates)),
        "app.settings" => sess
            .driver
            .open_modal(ModalKind::Settings(SettingsTab::General)),
        "file.new-note" => sess.driver.open_modal(ModalKind::Capture(CaptureTab::Note)),
        "file.new-quote" => sess
            .driver
            .open_modal(ModalKind::Capture(CaptureTab::Quote)),
        "file.capture-url" => sess.driver.open_modal(ModalKind::Capture(CaptureTab::Url)),
        "file.import" => sess
            .driver
            .open_modal(ModalKind::Capture(CaptureTab::Import)),
        "edit.find" => sess.driver.act(inkling_app::InklingApp::focus_search),
        "view.everything" => sess.driver.navigate(Route::Everything),
        "view.shuffle" => sess.driver.navigate(Route::Shuffle),
        "view.trash" => sess.driver.navigate(Route::Trash),
        "view.sidebar" => sess.driver.act(|s| s.sidebar.toggle()),
        "view.inspector" => sess.driver.act(|s| s.inspector.toggle()),
        "view.theme-dark" => sess.driver.set_theme(InklingThemeMode::Dark),
        "view.theme-light" => sess.driver.set_theme(InklingThemeMode::Light),
        "help.shortcuts" => sess.driver.open_modal(ModalKind::Shortcuts),
        "help.licenses" => sess
            .driver
            .open_modal(ModalKind::Settings(SettingsTab::OpenSource)),
        other => {
            return Err(McpError::invalid_params(
                format!("unknown menu_id `{other}`"),
                None,
            ));
        }
    }
    Ok(format!(
        "Triggered menu `{menu_id}`; route={:?}, modal={:?}",
        sess.driver.rt.state.route, sess.driver.rt.state.modal
    ))
}

fn navigate_cmd(session: &mut Option<LiveSession>, target: &str) -> Result<String, McpError> {
    let sess = require_session(session)?;
    match target {
        "everything" => sess.driver.navigate(Route::Everything),
        "shuffle" => sess.driver.navigate(Route::Shuffle),
        "trash" => sess.driver.navigate(Route::Trash),
        "onboarding" => sess.driver.navigate(Route::Onboarding),
        "about" => sess.driver.open_modal(ModalKind::About),
        "shortcuts" => sess.driver.open_modal(ModalKind::Shortcuts),
        "settings" => sess
            .driver
            .open_modal(ModalKind::Settings(SettingsTab::General)),
        "capture" => sess.driver.open_modal(ModalKind::Capture(CaptureTab::Note)),
        "new-space" => sess.driver.act(inkling_app::InklingApp::open_new_space),
        other => {
            if let Some(id) = other.strip_prefix("space:") {
                sess.driver.navigate(Route::Space(id.to_owned()));
            } else if let Some(id) = other.strip_prefix("item:") {
                sess.driver.act(|s| s.open_item(id.to_owned()));
            } else {
                return Err(McpError::invalid_params(
                    format!("unknown target `{other}`"),
                    None,
                ));
            }
        }
    }
    Ok(format!(
        "Navigated; route={:?}, modal={:?}",
        sess.driver.rt.state.route, sess.driver.rt.state.modal
    ))
}

async fn inspect_state_cmd(session: &mut Option<LiveSession>) -> Result<String, McpError> {
    let sess = require_session(session)?;
    let db_active = sess
        .workspace
        .db
        .list_cards(&CardScope::Active {}, None, 200)
        .await
        .map_or(0, |p| p.cards.len());
    let db_archived = sess
        .workspace
        .db
        .list_cards(&CardScope::Archived {}, None, 200)
        .await
        .map_or(0, |p| p.cards.len());
    let db_spaces = sess.workspace.db.list_spaces().await.map_or(0, |v| v.len());
    let s = &sess.driver.rt.state;
    let summary = serde_json::json!({
        "viewport": [sess.driver.viewport.0, sess.driver.viewport.1],
        "route": format!("{:?}", s.route),
        "modal": format!("{:?}", s.modal),
        "theme": s.settings.theme.label(),
        "card_size": s.library.card_size.label(),
        "search_query": s.search.text,
        "kind_filter": s.library.kind_filter.label(),
        "visible_cards": s.current_visible_cards().len(),
        "selected_count": s.library.selected_ids.len(),
        "sidebar_open": s.sidebar.is_open(),
        "inspector_open": s.inspector.is_open(),
        "toast": s.toast.as_ref().map(|t| &t.message),
        "error_banner": &s.library.error_banner,
        "sqlite": {
            "active_items": db_active,
            "archived_items": db_archived,
            "spaces": db_spaces,
        }
    });
    Ok(serde_json::to_string_pretty(&summary).unwrap_or_default())
}
