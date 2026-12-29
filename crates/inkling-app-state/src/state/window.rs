//! Where the window was left, so it opens there again.

use super::app::InklingApp;
use rune::WindowPlacement;
use std::time::{Duration, Instant};

/// The setting the place is kept under.
pub const WINDOW_SETTING: &str = "window.placement";
/// A drag reports many places; only the one it settles on is written.
const SETTLE: Duration = Duration::from_millis(500);

fn encode(place: &WindowPlacement) -> String {
    let (x, y) = place.position;
    let (width, height) = place.content_size;
    format!(
        "{x} {y} {width} {height} {} {} {}",
        place.scale,
        u8::from(place.maximized),
        u8::from(place.full_screen)
    )
}

/// Reads what [`WINDOW_SETTING`] holds. Anything unexpected is no place at all.
#[must_use]
pub fn decode_window(raw: &str) -> Option<WindowPlacement> {
    let mut parts = raw.split_ascii_whitespace();
    let mut next = || parts.next();
    let position = (next()?.parse().ok()?, next()?.parse().ok()?);
    let content_size: (u32, u32) = (next()?.parse().ok()?, next()?.parse().ok()?);
    let scale: f64 = next()?.parse().ok()?;
    let maximized = next()? == "1";
    let full_screen = next()? == "1";
    let usable = content_size.0 > 0 && content_size.1 > 0 && scale.is_finite() && scale > 0.0;
    usable.then(|| WindowPlacement {
        position,
        content_position: position,
        content_size,
        scale,
        maximized,
        full_screen,
        ..WindowPlacement::default()
    })
}

impl InklingApp {
    /// Notes where the window is now. When that is news, says how long to wait
    /// before [`Self::save_window_if_settled`].
    pub fn window_placed(&mut self, place: WindowPlacement, now: Instant) -> Option<Duration> {
        if place.minimized {
            return None;
        }
        // Maximized and full-screen windows keep the frame they go back to. Windows
        // reports it; elsewhere it is the last one seen before.
        let previous = self.settings.window;
        let (position, content_size) = place
            .restore
            .or_else(|| {
                previous
                    .filter(|_| place.maximized || place.full_screen)
                    .map(|was| (was.position, was.content_size))
            })
            .unwrap_or((place.position, place.content_size));
        if content_size.0 == 0 || content_size.1 == 0 {
            return None;
        }
        let kept = WindowPlacement {
            position,
            content_position: position,
            content_size,
            scale: place.scale,
            maximized: place.maximized,
            full_screen: place.full_screen,
            ..WindowPlacement::default()
        };
        if previous == Some(kept) {
            return None;
        }
        self.settings.window = Some(kept);
        self.settings.window_moved = Some(now);
        Some(SETTLE)
    }

    /// Writes the place once the window has stopped moving. Returns how much
    /// longer to wait, if it has not.
    pub fn save_window_if_settled(&mut self, now: Instant) -> Option<Duration> {
        let moved = self.settings.window_moved?;
        let wait = SETTLE.saturating_sub(now.saturating_duration_since(moved));
        if wait.is_zero() {
            self.save_window();
            return None;
        }
        Some(wait)
    }

    /// Writes a place not yet written, as the app quits.
    pub fn save_window(&mut self) {
        if self.settings.window_moved.take().is_some()
            && let Some(place) = self.settings.window
            && let Some(sink) = &self.persistence
        {
            sink.save_setting(WINDOW_SETTING, &encode(&place));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(x: i32, width: u32) -> WindowPlacement {
        WindowPlacement {
            position: (x, 40),
            content_position: (x, 40),
            content_size: (width, 800),
            scale: 2.0,
            ..WindowPlacement::default()
        }
    }

    #[test]
    fn a_saved_place_reads_back_and_junk_does_not() {
        let kept = WindowPlacement {
            maximized: true,
            ..place(-1200, 900)
        };
        assert_eq!(decode_window(&encode(&kept)), Some(kept));
        for junk in [
            "",
            "1 2 3",
            "1 2 0 0 1 0 0",
            "1 2 3 4 NaN 0 0",
            "a b c d e f g",
        ] {
            assert_eq!(decode_window(junk), None, "{junk}");
        }
    }

    #[test]
    fn a_maximized_window_keeps_the_frame_it_goes_back_to() {
        let mut app = InklingApp::new_empty();
        let now = Instant::now();
        assert!(app.window_placed(place(100, 900), now).is_some());
        assert!(app.window_placed(place(100, 900), now).is_none());
        let maximized = WindowPlacement {
            maximized: true,
            ..place(0, 3000)
        };
        app.window_placed(maximized, now);
        let kept = app.settings.window.expect("kept");
        assert!(kept.maximized);
        assert_eq!((kept.position, kept.content_size), ((100, 40), (900, 800)));
        // Minimizing says nothing about where the window belongs.
        let minimized = WindowPlacement {
            minimized: true,
            ..place(-32000, 100)
        };
        assert!(app.window_placed(minimized, now).is_none());
    }

    #[test]
    fn a_place_is_written_only_once_the_window_settles() {
        let mut app = InklingApp::new_empty();
        let start = Instant::now();
        app.window_placed(place(100, 900), start);
        assert!(app.save_window_if_settled(start).is_some());
        assert!(app.settings.window_moved.is_some());
        assert_eq!(app.save_window_if_settled(start + SETTLE), None);
        assert!(app.settings.window_moved.is_none());
    }
}
