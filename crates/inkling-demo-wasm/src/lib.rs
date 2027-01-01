//! Browser WASM island compiling Inkling's real Rust Anomaly Rune UI (`inkling_views_shell`)
//! and state machine (`inkling_app_state`) directly to `wasm32-unknown-unknown`.

#![forbid(unsafe_code)]

use inkling_app_state::{InklingApp, backend::demo_library_store};
use inkling_rune_kit::InklingThemeMode;
use serde_json::Value;

/// Island name registered with [`rune::web::register_island`] and mounted from the marketing site.
pub const ISLAND_NAME: &str = "inkling-demo";

/// Props accepted from the React host when mounting or updating the demo island.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DemoProps {
    pub theme: Option<InklingThemeMode>,
}

/// Parses JSON props passed from JavaScript into [`DemoProps`].
pub fn parse_props(json: &str) -> Result<DemoProps, String> {
    let trimmed = json.trim();
    if trimmed.is_empty() {
        return Ok(DemoProps::default());
    }
    let value: Value =
        serde_json::from_str(trimmed).map_err(|err| format!("invalid demo props JSON: {err}"))?;
    let Some(obj) = value.as_object() else {
        return Err("demo props must be a JSON object".to_owned());
    };
    let theme = match obj.get("theme").and_then(Value::as_str) {
        Some("dark") => Some(InklingThemeMode::Dark),
        Some("light") => Some(InklingThemeMode::Light),
        Some("dark-high-contrast") => Some(InklingThemeMode::DarkHighContrast),
        Some("light-high-contrast") => Some(InklingThemeMode::LightHighContrast),
        Some(other) => return Err(format!("unknown theme mode: {other}")),
        None => None,
    };
    Ok(DemoProps { theme })
}

/// Builds the seeded in-memory [`InklingApp`] rendered by the browser demo island.
#[must_use]
pub fn initial_demo_app(props: &DemoProps) -> InklingApp {
    let mut app = InklingApp::new_empty();
    app.library = demo_library_store();
    app.settings.theme = props.theme.unwrap_or(InklingThemeMode::Dark);
    app
}

#[cfg(target_arch = "wasm32")]
struct MountedDemoIsland {
    app: rune::AppHandle<InklingApp>,
    island: rune::IslandHandle,
}

#[cfg(target_arch = "wasm32")]
impl rune::web::JsMountedIsland for MountedDemoIsland {
    fn update(&self, props_json: &str) -> Result<(), String> {
        let props = parse_props(props_json)?;
        if let Some(theme) = props.theme {
            self.app.update_island(&self.island, move |state, _tx| {
                state.settings.theme = theme;
            });
        }
        Ok(())
    }

    fn unmount(&self) {
        self.island.unmount();
    }

    fn is_mounted(&self) -> bool {
        self.island.is_mounted()
    }
}

/// Registers the `"inkling-demo"` Rune island when the compiled WebAssembly module loads.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() -> Result<(), wasm_bindgen::JsValue> {
    rune::web::register_island(ISLAND_NAME, |host, props_json| {
        let props = parse_props(props_json)?;
        let mut spec =
            rune::AppSpec::without_init("Inkling", (1280.0, 760.0), inkling_views_shell::root_view);
        spec.on_key = Some(inkling_views_shell::on_key);
        spec.setup = Some(|s: &mut InklingApp, waker: rune::Waker| {
            s.pictures.start(waker);
        });
        let app = spec.with_state(initial_demo_app(&props));
        let (app_handle, island_handle) = host.mount(app)?;
        Ok(Box::new(MountedDemoIsland {
            app: app_handle,
            island: island_handle,
        }))
    })
    .map_err(|err| wasm_bindgen::JsValue::from_str(&err))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_props_handles_empty_and_theme_values() {
        assert_eq!(parse_props("").unwrap(), DemoProps::default());
        assert_eq!(parse_props("{}").unwrap(), DemoProps::default());
        assert_eq!(
            parse_props(r#"{"theme":"light"}"#).unwrap(),
            DemoProps {
                theme: Some(InklingThemeMode::Light),
            }
        );
        assert_eq!(
            parse_props(r#"{"theme":"dark"}"#).unwrap(),
            DemoProps {
                theme: Some(InklingThemeMode::Dark),
            }
        );
        assert!(parse_props("[]").is_err());
        assert!(parse_props(r#"{"theme":"sepia"}"#).is_err());
    }

    #[test]
    fn initial_demo_app_seeds_library_and_defaults_to_dark() {
        let app = initial_demo_app(&DemoProps::default());
        assert_eq!(app.settings.theme, InklingThemeMode::Dark);
        assert!(app.library.cards.len() >= 10);
        assert!(app.library.spaces.len() >= 3);
    }
}
