//! Settings offers the config that connects an AI app, ready to copy.

use inkling_app::root_view;
use inkling_app::state::InklingApp;
use inkling_app_state::SettingsTab;
use rune::{Env, Runtime};

#[test]
fn the_config_is_copied_from_settings() {
    let mut app = InklingApp::new_empty();
    app.settings.mcp_config = r#"{"mcpServers":{}}"#.to_owned();
    app.open_settings(SettingsTab::AiMcp);

    let env = Env {
        system_dark: false,
        scale: 1.0,
    };
    let mut rt = Runtime::new(app, root_view, (1440.0, 900.0), env);
    rt.frame(0.0);
    rt.frame(1.0 / 60.0);

    let (x, y) = rt.find("setting-mcp-copy").expect("the Copy config button");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);

    assert!(rt.state.toast.is_some(), "the person is told it was copied");
}
