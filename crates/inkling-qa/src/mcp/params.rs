//! Parameter schemas for the `inkling-qa` free-form MCP server.

use rmcp::schemars;
use serde::Deserialize;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct StartSessionParams {
    /// Fixture profile: "empty", "demo", "stress", or "fault".
    pub fixture: String,
    /// Initial viewport width in logical points (default 1440).
    pub width: Option<f32>,
    /// Initial viewport height in logical points (default 900).
    pub height: Option<f32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PointParams {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DragParams {
    pub from_x: f32,
    pub from_y: f32,
    pub to_x: f32,
    pub to_y: f32,
    pub steps: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct KeyTargetParams {
    pub key: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RoleTargetParams {
    pub role: String,
    pub name: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TypeTextParams {
    pub text: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PressKeyParams {
    /// Key name: `"Escape"`, `"Enter"`, `"Tab"`, `"Backspace"`, `"ArrowUp"`, `"ArrowDown"`, `"ArrowLeft"`, `"ArrowRight"`, `"Space"`, or a single character like `"k"`, `"n"`, `"1"`, `","`, `"/"`.
    pub key: String,
    pub cmd: Option<bool>,
    pub shift: Option<bool>,
    pub alt: Option<bool>,
    pub ctrl: Option<bool>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ScrollParams {
    pub x: f32,
    pub y: f32,
    pub dx: Option<f32>,
    pub dy: f32,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ResizeParams {
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AdvanceParams {
    pub seconds: f64,
    pub frames: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct NavigateParams {
    /// "everything", "shuffle", "trash", "onboarding", "about", "shortcuts", "settings", "capture", "new-space", "space:<id>", or "item:<id>".
    pub target: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SetThemeParams {
    /// "dark", "light", "dark-hc", or "light-hc".
    pub theme: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LiveSnapParams {
    /// Destination path for the live rendered PNG screenshot.
    pub png_path: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DiffPngParams {
    pub before: String,
    pub after: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ChaosParams {
    /// Optional error banner message (`null` clears it).
    pub error_banner: Option<String>,
    /// Optional simulated background indexing job count.
    pub active_jobs: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MenuIdParams {
    /// Menu action id (e.g. "app.about", "app.settings", "file.new-note", "view.sidebar", "view.inspector", "view.theme-light").
    pub menu_id: String,
}
