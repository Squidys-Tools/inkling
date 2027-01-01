//! Add → Screenshot in the window system: hide inkling, grab each display, put an overlay over
//! it, and save what the person chose. The flow itself is `inkling_screenshots::capture`.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
#[cfg(feature = "screen-capture")]
use std::time::Duration;

use inkling_app_state::InklingApp;
use inkling_app_state::state::{BackendEvent, FeedSender};
use inkling_core::now_millis;
use inkling_jobs::files::{NewFile, save_file};
use inkling_screenshots::capture::{
    Display, Frame, GrabError, Outcome, Screen, ScreenCapture, ScreenHost, matching_screen,
};
use inkling_server::state::AppState;
use inkling_views_shell::screenshot::{
    ScreenshotOverlay, screenshot_overlay_key, screenshot_overlay_view,
};
use rune::{
    AppHandle, Availability, DisplayTarget, KeyPolicy, OverlayHandle, OverlayLevel, OverlayOptions,
    OverlayPlacement, OverlaySpec, Pixels,
};

/// Nothing says when the compositor has drawn the frame without our window.
#[cfg(feature = "screen-capture")]
const HIDE_WAIT: Duration = if cfg!(target_os = "linux") {
    Duration::from_millis(300)
} else {
    Duration::from_millis(200)
};

const NEEDS_PERMISSION: &str = "To take screenshots, allow Inkling in System Settings, Privacy & \
                                Security, Screen Recording, then reopen it.";
const UNAVAILABLE: &str = "The screen can't be captured here. Take a screenshot with your \
                           system's tool and add the file instead.";

pub(crate) struct RuneScreenHost {
    window: AppHandle<InklingApp>,
    /// Weak: the capture owns its host.
    capture: Weak<ScreenCapture>,
    /// Set when an overlay could not be put on screen.
    no_overlay: Arc<AtomicBool>,
    hid_window: AtomicBool,
    frames: Mutex<Vec<Pixels>>,
    overlays: Mutex<Vec<OverlayHandle<ScreenshotOverlay>>>,
}

impl std::fmt::Debug for RuneScreenHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuneScreenHost").finish_non_exhaustive()
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn unavailable(error: impl std::fmt::Display) -> GrabError {
    GrabError::Unavailable(error.to_string())
}

/// macOS asks for screen recording the first time; until it is granted a grab shows only the
/// wallpaper.
#[cfg(all(feature = "screen-capture", target_os = "macos"))]
fn require_permission() -> Result<(), GrabError> {
    use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
    if CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() {
        Ok(())
    } else {
        Err(GrabError::NeedsPermission)
    }
}

#[cfg(all(feature = "screen-capture", not(target_os = "macos")))]
#[allow(clippy::unnecessary_wraps)]
fn require_permission() -> Result<(), GrabError> {
    Ok(())
}

#[cfg(feature = "screen-capture")]
fn grab_monitor(monitor: &xcap::Monitor) -> xcap::XCapResult<Frame> {
    Ok(Frame {
        display: Display {
            x: monitor.x()?,
            y: monitor.y()?,
            width: monitor.width()?,
            height: monitor.height()?,
            primary: monitor.is_primary()?,
        },
        image: monitor.capture_image()?,
    })
}

/// The window system's name for the display that was grabbed. Call on the UI thread.
fn target(display: Display) -> DisplayTarget {
    let screens = rune::displays();
    let positions: Vec<Screen> = screens
        .iter()
        .map(|s| Screen {
            x: s.position.0,
            y: s.position.1,
            scale: s.scale,
        })
        .collect();
    matching_screen(display, &positions)
        .and_then(|found| screens.get(found))
        .and_then(|screen| screen.id.clone())
        .map_or(DisplayTarget::Primary, DisplayTarget::Id)
}

impl RuneScreenHost {
    pub(crate) fn new(
        window: AppHandle<InklingApp>,
        capture: &Arc<ScreenCapture>,
        no_overlay: Arc<AtomicBool>,
    ) -> Self {
        Self {
            window,
            capture: Arc::downgrade(capture),
            no_overlay,
            hid_window: AtomicBool::new(false),
            frames: Mutex::new(Vec::new()),
            overlays: Mutex::new(Vec::new()),
        }
    }

    fn overlay(
        &self,
        index: u32,
        display: Display,
        frame: Pixels,
        pointed: Arc<AtomicU32>,
    ) -> OverlayHandle<ScreenshotOverlay> {
        let capture = self.capture.clone();
        let no_overlay = Arc::clone(&self.no_overlay);
        self.window.overlay(move || {
            let mut spec =
                OverlaySpec::new("inkling-screenshot", (1.0, 1.0), screenshot_overlay_view)
                    .interactive(true)
                    .options(OverlayOptions {
                        placement: Some(OverlayPlacement::FullScreen),
                        display: target(display),
                        level: OverlayLevel::AboveOverlays,
                        keys: if display.primary {
                            KeyPolicy::Exclusive
                        } else {
                            KeyPolicy::OnDemand
                        },
                        ..OverlayOptions::default()
                    })
                    .on_availability(|s: &mut ScreenshotOverlay, availability, _| {
                        if availability == Availability::Unavailable {
                            s.unavailable();
                        }
                    });
            spec.on_key = Some(screenshot_overlay_key);
            let settle = Arc::new(move |choice| {
                if let Some(capture) = capture.upgrade() {
                    capture.choose(choice);
                }
            });
            let state = ScreenshotOverlay::new(index, frame, pointed, settle, no_overlay);
            (spec, state)
        })
    }
}

impl ScreenHost for RuneScreenHost {
    #[cfg(feature = "screen-capture")]
    fn grab(&self) -> Result<Vec<Frame>, GrabError> {
        require_permission()?;
        if self.window.is_visible() && self.window.is_minimized() != Some(true) {
            self.window.hide();
            self.hid_window.store(true, Ordering::Relaxed);
            std::thread::sleep(HIDE_WAIT);
        }
        let frames: Vec<Frame> = xcap::Monitor::all()
            .map_err(unavailable)?
            .iter()
            .map(|monitor| grab_monitor(monitor).map_err(unavailable))
            .collect::<Result<_, _>>()?;
        *locked(&self.frames) = frames
            .iter()
            .map(|f| Pixels::from_rgba(f.image.width(), f.image.height(), f.image.as_raw().clone()))
            .collect();
        Ok(frames)
    }

    #[cfg(not(feature = "screen-capture"))]
    fn grab(&self) -> Result<Vec<Frame>, GrabError> {
        Err(GrabError::Unavailable(
            "screen capture is not enabled in this build".to_owned(),
        ))
    }

    fn open_overlays(&self, displays: &[Display]) -> Result<(), GrabError> {
        let frames = std::mem::take(&mut *locked(&self.frames));
        let primary = displays.iter().position(|d| d.primary).unwrap_or(0);
        let pointed = Arc::new(AtomicU32::new(u32::try_from(primary).unwrap_or(0)));
        let mut overlays = locked(&self.overlays);
        for (index, (&display, frame)) in displays.iter().zip(frames).enumerate() {
            let index = u32::try_from(index).map_err(unavailable)?;
            overlays.push(self.overlay(index, display, frame, Arc::clone(&pointed)));
            // The picture is already in memory, so there is nothing to wait for.
            if let Some(capture) = self.capture.upgrade() {
                capture.painted(index);
            }
        }
        Ok(())
    }

    fn show_overlays(&self) {
        for (index, overlay) in locked(&self.overlays).iter().enumerate() {
            overlay.show();
            if index == 0 {
                overlay.request_keys();
            }
        }
    }

    fn finish(&self) {
        // inkling comes back under the overlays, so the desktop does not flash between them.
        if self.hid_window.swap(false, Ordering::Relaxed) {
            self.window.show();
            self.window.focus();
        }
        for overlay in locked(&self.overlays).drain(..) {
            overlay.close();
        }
        locked(&self.frames).clear();
    }
}

async fn save(state: &AppState, png: &[u8], space: Option<&str>) -> Result<(), String> {
    let name = format!("screenshot-{}.png", now_millis());
    let saved = save_file(
        &state.db,
        &state.paths,
        NewFile {
            name: &name,
            mime_type: Some("image/png"),
            kind: None,
            bytes: png,
            source_label: None,
            sample: false,
        },
    )
    .await
    .map_err(|err| format!("Couldn't save the screenshot: {err}"))?;
    if let Some(space) = space
        && let Err(error) = state.db.add_to_space(space, &saved.detail.id).await
    {
        // The screenshot is saved; only its place in the Space is missing.
        tracing::warn!(%error, "could not add the screenshot to its Pile");
    }
    state.emit_item_changed(&saved.detail.id);
    Ok(())
}

/// Runs one screenshot from the request to the saved card.
pub(crate) async fn take(
    state: AppState,
    space: Option<String>,
    no_overlay: Arc<AtomicBool>,
    feed: FeedSender,
) {
    no_overlay.store(false, Ordering::Relaxed);
    let problem = match state.screen.capture().await {
        Outcome::Captured(png) => save(&state, &png, space.as_deref()).await.err(),
        Outcome::Canceled => no_overlay
            .load(Ordering::Relaxed)
            .then(|| UNAVAILABLE.to_owned()),
        Outcome::NeedsPermission => Some(NEEDS_PERMISSION.to_owned()),
        Outcome::Unavailable => Some(UNAVAILABLE.to_owned()),
    };
    if let Some(problem) = problem {
        feed.send(BackendEvent::Problem(problem));
    }
}
