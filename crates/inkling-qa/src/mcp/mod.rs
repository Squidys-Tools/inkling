//! Free-form pure-Rust `rmcp` MCP server (`inkling-qa mcp`) giving an AI QA agent complete
//! human-like control over a live Inkling session.

mod actor;
pub mod params;

use std::path::PathBuf;

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{ServerCapabilities, ServerConfig};
use rmcp::{ErrorData as McpError, ServerHandler, tool, tool_handler, tool_router};
use tokio::sync::{mpsc, oneshot};

use crate::audit::diff_png_files;

use actor::{ActorCmd, ActorRequest, spawn_ui_actor};
use params::{
    AdvanceParams, ChaosParams, DiffPngParams, DragParams, KeyTargetParams, LiveSnapParams,
    MenuIdParams, NavigateParams, PointParams, PressKeyParams, ResizeParams, RoleTargetParams,
    ScrollParams, SetThemeParams, StartSessionParams, TypeTextParams,
};

/// Interactive `rmcp` MCP server backed by a dedicated single-thread UI actor owning
/// the isolated [`crate::fixtures::QaWorkspace`] + [`crate::driver::QaDriver`].
#[derive(Clone)]
pub struct InklingQaMcp {
    cmd_tx: mpsc::UnboundedSender<ActorRequest>,
    app_binary: PathBuf,
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

impl std::fmt::Debug for InklingQaMcp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InklingQaMcp")
            .field("app_binary", &self.app_binary)
            .finish_non_exhaustive()
    }
}

#[tool_router]
impl InklingQaMcp {
    /// Creates a new QA MCP server pointing at the compiled `inkling-app` binary.
    #[must_use]
    pub fn new(app_binary: PathBuf) -> Self {
        Self {
            cmd_tx: spawn_ui_actor(),
            app_binary,
            tool_router: Self::tool_router(),
        }
    }

    async fn dispatch(&self, cmd: ActorCmd) -> Result<String, McpError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.cmd_tx
            .send(ActorRequest {
                cmd,
                reply: reply_tx,
            })
            .map_err(|_| McpError::internal_error("qa ui actor stopped", None))?;
        reply_rx
            .await
            .map_err(|_| McpError::internal_error("qa ui actor dropped reply", None))?
    }

    #[tool(
        description = "Start a fresh isolated Inkling QA sandbox with a real SQLite library (empty, demo, stress, or fault)."
    )]
    async fn qa_start_session(
        &self,
        Parameters(params): Parameters<StartSessionParams>,
    ) -> Result<String, McpError> {
        self.dispatch(ActorCmd::StartSession(params)).await
    }

    #[tool(
        description = "Move the mouse pointer to (x, y) to hover and trigger hover/peek states."
    )]
    async fn qa_hover(&self, Parameters(p): Parameters<PointParams>) -> Result<String, McpError> {
        self.dispatch(ActorCmd::Hover(p)).await
    }

    #[tool(description = "Left-click any arbitrary coordinate (x, y) in the live window.")]
    async fn qa_click(&self, Parameters(p): Parameters<PointParams>) -> Result<String, McpError> {
        self.dispatch(ActorCmd::Click(p)).await
    }

    #[tool(description = "Right-click any arbitrary coordinate (x, y) in the live window.")]
    async fn qa_right_click(
        &self,
        Parameters(p): Parameters<PointParams>,
    ) -> Result<String, McpError> {
        self.dispatch(ActorCmd::RightClick(p)).await
    }

    #[tool(
        description = "Click-and-drag smoothly from (from_x, from_y) to (to_x, to_y) to resize panes, reorder Spaces, or drag cards."
    )]
    async fn qa_drag(&self, Parameters(p): Parameters<DragParams>) -> Result<String, McpError> {
        self.dispatch(ActorCmd::Drag(p)).await
    }

    #[tool(description = "Click a keyed interactive element in the live Inkling window.")]
    async fn qa_click_key(
        &self,
        Parameters(p): Parameters<KeyTargetParams>,
    ) -> Result<String, McpError> {
        self.dispatch(ActorCmd::ClickKey(p)).await
    }

    #[tool(description = "Click an interactive control by WAI-ARIA role and accessible name.")]
    async fn qa_click_role(
        &self,
        Parameters(p): Parameters<RoleTargetParams>,
    ) -> Result<String, McpError> {
        self.dispatch(ActorCmd::ClickRole(p)).await
    }

    #[tool(
        description = "Type arbitrary UTF-8 text into whichever input or editor currently holds focus."
    )]
    async fn qa_type_text(
        &self,
        Parameters(p): Parameters<TypeTextParams>,
    ) -> Result<String, McpError> {
        self.dispatch(ActorCmd::TypeText(p)).await
    }

    #[tool(
        description = "Press a real keyboard key or chord (e.g. Escape, Enter, Tab, or cmd+k, cmd+shift+b)."
    )]
    async fn qa_press_key(
        &self,
        Parameters(p): Parameters<PressKeyParams>,
    ) -> Result<String, McpError> {
        self.dispatch(ActorCmd::PressKey(p)).await
    }

    #[tool(
        description = "Send a mouse wheel / trackpad scroll delta (dx, dy) at coordinate (x, y)."
    )]
    async fn qa_scroll(&self, Parameters(p): Parameters<ScrollParams>) -> Result<String, McpError> {
        self.dispatch(ActorCmd::Scroll(p)).await
    }

    #[tool(
        description = "Dynamically resize the live Inkling window to any arbitrary (width, height)."
    )]
    async fn qa_resize(&self, Parameters(p): Parameters<ResizeParams>) -> Result<String, McpError> {
        self.dispatch(ActorCmd::Resize(p)).await
    }

    #[tool(
        description = "Advance the animation clock by `seconds` across `frames` to inspect springs, Blot blinks, or goo motion."
    )]
    async fn qa_advance_time(
        &self,
        Parameters(p): Parameters<AdvanceParams>,
    ) -> Result<String, McpError> {
        self.dispatch(ActorCmd::AdvanceTime(p)).await
    }

    #[tool(
        description = "Fire any native OS menu action by id (app.about, app.settings, file.new-note, view.sidebar, view.inspector, view.theme-light, etc.)."
    )]
    async fn qa_trigger_menu(
        &self,
        Parameters(p): Parameters<MenuIdParams>,
    ) -> Result<String, McpError> {
        self.dispatch(ActorCmd::TriggerMenu(p)).await
    }

    #[tool(description = "Navigate directly to a route or modal in the live Inkling session.")]
    async fn qa_navigate(
        &self,
        Parameters(p): Parameters<NavigateParams>,
    ) -> Result<String, McpError> {
        self.dispatch(ActorCmd::Navigate(p)).await
    }

    #[tool(description = "Switch visual theme (dark, light, dark-hc, light-hc).")]
    async fn qa_set_theme(
        &self,
        Parameters(p): Parameters<SetThemeParams>,
    ) -> Result<String, McpError> {
        self.dispatch(ActorCmd::SetTheme(p)).await
    }

    #[tool(
        description = "Inject or clear chaos states (error banners, background indexing jobs) to test resilience on the fly."
    )]
    async fn qa_inject_chaos(
        &self,
        Parameters(p): Parameters<ChaosParams>,
    ) -> Result<String, McpError> {
        self.dispatch(ActorCmd::InjectChaos(p)).await
    }

    #[tool(
        description = "Render the LIVE CURRENT interactive session state directly to a PNG file via CpuPainter and audit its luminance/variance."
    )]
    async fn qa_snapshot_png(
        &self,
        Parameters(p): Parameters<LiveSnapParams>,
    ) -> Result<String, McpError> {
        self.dispatch(ActorCmd::SnapshotPng(p)).await
    }

    #[tool(
        description = "Diff two PNG screenshots quantitatively (RMSE & changed pixel percentage)."
    )]
    async fn qa_diff_png(
        &self,
        Parameters(p): Parameters<DiffPngParams>,
    ) -> Result<String, McpError> {
        let diff = diff_png_files(&PathBuf::from(p.before), &PathBuf::from(p.after))
            .map_err(|e| McpError::internal_error(e, None))?;
        serde_json::to_string_pretty(&diff)
            .map_err(|e| McpError::internal_error(e.to_string(), None))
    }

    #[tool(
        description = "Inspect the live Inkling app state, WAI-ARIA tree, or SQLite database contents."
    )]
    async fn qa_inspect_state(&self) -> Result<String, McpError> {
        self.dispatch(ActorCmd::InspectState).await
    }

    #[tool(
        description = "Run WAI-ARIA accessibility, key-warning, occlusion, and layout-bounds audits on the live frame."
    )]
    async fn qa_audit(&self) -> Result<String, McpError> {
        self.dispatch(ActorCmd::Audit).await
    }

    #[tool(description = "Return the complete WAI-ARIA accessibility tree JSON of the live frame.")]
    async fn qa_get_a11y(&self) -> Result<String, McpError> {
        self.dispatch(ActorCmd::GetA11y).await
    }

    #[tool(
        description = "Run the baseline automated regression suite (optional convenience check in addition to free-form exploration)."
    )]
    async fn qa_run_suite(&self) -> Result<String, McpError> {
        self.dispatch(ActorCmd::RunSuite).await
    }
}

#[allow(clippy::unused_async_trait_impl)]
#[tool_handler]
impl ServerHandler for InklingQaMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Free-form human-like QA harness for Inkling (Anomaly Rune desktop client).",
        )
    }
}
