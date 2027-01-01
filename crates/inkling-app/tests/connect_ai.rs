//! Settings connects AI apps: a button for each app it knows, and the config for any other.

use inkling_app::root_view;
use inkling_app::state::InklingApp;
use inkling_app_state::SettingsTab;
use inkling_app_state::state::{AiApp, AiApps};
use rune::{Env, Runtime};

fn ai_settings(mut app: InklingApp) -> Runtime<InklingApp> {
    app.open_settings(SettingsTab::AiMcp);
    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);
    rt
}

#[test]
fn the_config_is_copied_from_settings() {
    let mut app = InklingApp::new_empty();
    app.settings.mcp_config = r#"{"mcpServers":{}}"#.to_owned();
    let mut rt = ai_settings(app);

    let (x, y) = rt.find("setting-mcp-copy").expect("the Copy config button");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);

    assert!(rt.state.toast.is_some(), "the person is told it was copied");
}

#[test]
fn each_known_app_has_its_own_button() {
    let mut app = InklingApp::new_empty();
    app.settings.ai_apps = Some(AiApps::default());
    let rt = ai_settings(app);

    assert!(rt.find("setting-ai-claude").is_some());
    assert!(rt.find("setting-ai-lmstudio").is_some());
}

#[test]
fn removing_an_app_asks_first() {
    let mut app = InklingApp::new_empty();
    app.settings.ai_apps = Some(AiApps {
        connected: vec![AiApp::Claude],
        command: None,
    });
    let mut rt = ai_settings(app);
    let mut click = |key: &str| {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key}"));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        rt.frame(1.0 / 60.0);
        rt.state.settings.removing_ai
    };

    assert_eq!(click("setting-ai-claude"), Some(AiApp::Claude));
    assert_eq!(click("setting-ai-keep"), None);
    assert_eq!(click("setting-ai-claude"), Some(AiApp::Claude));
    assert_eq!(click("setting-ai-remove"), None);
}
