//! Keep running in the tray: closing the window only hides it, so saves from the
//! browser still arrive, and an icon in the tray brings it back or quits.

use std::cell::RefCell;
use std::sync::OnceLock;

use inkling_app_state::InklingApp;
use rune::{AppHandle, CloseResponse, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Tx};

use crate::links::APP_ID;

const ICON: &[u8] = include_bytes!("../../../assets/icons/icon.png");
const ICON_PIXELS: u32 = 64;

static WINDOW: OnceLock<AppHandle<InklingApp>> = OnceLock::new();

thread_local! {
    /// Made and dropped on the thread that runs the window.
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

/// The window the tray brings back.
pub fn attach(window: AppHandle<InklingApp>) {
    let _ = WINDOW.set(window);
}

/// Shows the window if it was put away. Does nothing without one.
pub fn show_window() {
    if let Some(window) = WINDOW.get() {
        window.open();
    }
}

/// With the setting on, closing hides the window instead of ending the app. If no
/// tray icon can be made, closing quits as usual.
pub fn on_close_request(app: &mut InklingApp, _: &mut Tx) -> CloseResponse {
    // What was typed is written now, in case nobody opens the window again.
    app.save_unsaved_edits();
    if app.settings.keep_in_tray
        && let Some(window) = WINDOW.get()
        && ensure(window)
    {
        window.hide();
        return CloseResponse::Defer;
    }
    CloseResponse::Close
}

/// Takes the icon away once the setting is turned off.
pub fn tidy(app: &InklingApp) {
    if !app.settings.keep_in_tray {
        TRAY.with_borrow_mut(|tray| *tray = None);
    }
}

fn ensure(window: &AppHandle<InklingApp>) -> bool {
    TRAY.with_borrow_mut(|tray| {
        if tray.is_none() {
            match make(window.clone()) {
                Ok(made) => *tray = Some(made),
                Err(err) => tracing::warn!("no tray icon could be made: {err}"),
            }
        }
        tray.is_some()
    })
}

fn make(window: AppHandle<InklingApp>) -> Result<Tray, rune::TrayError> {
    let item = |id: &str, label: &str| TrayItem::Action {
        id: id.to_owned(),
        label: label.to_owned(),
        enabled: true,
    };
    let spec = TraySpec::new(
        APP_ID,
        "Inkling",
        TrayIcon::from_png_resized(ICON, ICON_PIXELS)?,
    )
    .tooltip("Inkling")
    .menu(vec![
        item("open", "Open Inkling"),
        item("quit", "Quit Inkling"),
    ]);
    Tray::new(spec, move |event| match event {
        TrayEvent::Activate { token: Some(token) } => window.activate(token),
        TrayEvent::Activate { token: None } => window.open(),
        TrayEvent::Menu(id) if id == "open" => window.open(),
        TrayEvent::Menu(id) if id == "quit" => window.quit(),
        _ => {}
    })
}
