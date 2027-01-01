//! Add → Screenshot: take inkling out of the picture, freeze every display, let the person
//! choose on an overlay over each one, and crop the frozen frame.
//!
//! The window system is behind [`ScreenHost`], so the flow is the same for any window
//! toolkit and testable without one.

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder as _, RgbaImage, imageops};
use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;
use thiserror::Error;
use tokio::sync::{Notify, oneshot};

/// How long the overlays get to paint before they are shown regardless.
const OVERLAY_PAINT_WAIT: Duration = Duration::from_secs(3);

/// Where one display sits, in the desktop's own units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Display {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

/// One display, frozen at its native resolution.
#[derive(Debug)]
pub struct Frame {
    pub display: Display,
    pub image: RgbaImage,
}

#[derive(Debug, Error)]
pub enum GrabError {
    /// macOS has not given inkling screen recording.
    #[error("screen recording is not allowed")]
    NeedsPermission,
    #[error("the screen cannot be captured: {0}")]
    Unavailable(String),
}

/// A screen as the window system lists it: its position in physical pixels, and its scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub scale: f64,
}

/// The screen a captured display is. A capture library may answer in physical or in logical
/// units, depending on the system, so either match counts.
#[must_use]
pub fn matching_screen(display: Display, screens: &[Screen]) -> Option<usize> {
    let distance =
        |x: f64, y: f64| (x - f64::from(display.x)).abs() + (y - f64::from(display.y)).abs();
    screens
        .iter()
        .map(|s| {
            let (x, y) = (f64::from(s.x), f64::from(s.y));
            let scale = if s.scale > 0.0 { s.scale } else { 1.0 };
            distance(x, y).min(distance(x / scale, y / scale))
        })
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}

/// What the window system does for a capture. Every call may block.
pub trait ScreenHost: Send + Sync {
    /// Takes inkling's windows out of the picture, then grabs every display.
    fn grab(&self) -> Result<Vec<Frame>, GrabError>;
    /// Covers each display with its overlay, still hidden. An overlay is known by its index.
    fn open_overlays(&self, displays: &[Display]) -> Result<(), GrabError>;
    fn show_overlays(&self);
    /// Closes the overlays and brings inkling back. Called once after every `grab`.
    fn finish(&self);
}

/// A rectangle, and the size of the overlay it was dragged on, both in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub view_width: f64,
    pub view_height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Choice {
    Region {
        overlay: u32,
        region: Region,
    },
    /// A whole display: the named overlay's, else the primary one.
    Screen {
        overlay: Option<u32>,
    },
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Captured(Vec<u8>),
    Canceled,
    NeedsPermission,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Maps `region` onto pixels of a `width` by `height` frame, clamped to bounds.
///
/// The frame-to-view ratio supplies the display scale directly so 125% and mixed-DPI
/// displays match the captured frame; returns `None` when the clamped area is empty.
/// Matches `regionPixels` in `inkling-library-core`.
#[must_use]
pub fn region_pixels(region: Region, width: u32, height: u32) -> Option<PixelRect> {
    let Region {
        x,
        y,
        width: w,
        height: h,
        view_width,
        view_height,
    } = region;
    if ![x, y, w, h, view_width, view_height]
        .iter()
        .all(|n| n.is_finite())
        || view_width <= 0.0
        || view_height <= 0.0
    {
        return None;
    }
    // Each edge rounds on its own, so two regions that share an edge share its pixel column.
    let edge = |css: f64, view: f64, pixels: u32| {
        let scaled = (css.clamp(0.0, view) * (f64::from(pixels) / view)).round();
        // Clamped above, so it is within `0..=pixels`.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            scaled as u32
        }
    };
    let left = edge(x.min(x + w), view_width, width);
    let right = edge(x.max(x + w), view_width, width);
    let top = edge(y.min(y + h), view_height, height);
    let bottom = edge(y.max(y + h), view_height, height);
    (right > left && bottom > top).then_some(PixelRect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

/// Fast rather than small: the person is waiting, and the library re-reads it anyway.
fn png(image: &RgbaImage) -> Option<Vec<u8>> {
    let est = (image.width() as usize)
        .saturating_mul(image.height() as usize)
        .min(4 * 1024 * 1024);
    let mut out = Vec::with_capacity(est);
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Adaptive)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            ExtendedColorType::Rgba8,
        )
        .ok()?;
    Some(out)
}

fn crop(frames: &[Frame], choice: Choice) -> Option<Vec<u8>> {
    match choice {
        Choice::Cancel => None,
        // A region never falls back to the whole display: one covering nothing saves nothing.
        Choice::Region { overlay, region } => {
            let frame = frames.get(overlay as usize)?;
            let rect = region_pixels(region, frame.image.width(), frame.image.height())?;
            png(
                &imageops::crop_imm(&frame.image, rect.x, rect.y, rect.width, rect.height)
                    .to_image(),
            )
        }
        Choice::Screen { overlay } => {
            let frame = match overlay {
                Some(overlay) => frames.get(overlay as usize),
                None => frames
                    .iter()
                    .find(|f| f.display.primary)
                    .or_else(|| frames.first()),
            }?;
            png(&frame.image)
        }
    }
}

struct Session {
    /// Each overlay's frame as PNG, by index. Empty until the screen has been grabbed.
    frames: Vec<Arc<Vec<u8>>>,
    ready: HashSet<u32>,
    choice: Option<oneshot::Sender<Choice>>,
}

/// The one capture that can be waiting, shared by the host and the overlays' calls.
#[derive(Default)]
pub struct ScreenCapture {
    host: OnceLock<Arc<dyn ScreenHost>>,
    session: Mutex<Option<Session>>,
    painted: Notify,
}

impl std::fmt::Debug for ScreenCapture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScreenCapture")
            .field("has_host", &self.host.get().is_some())
            .finish_non_exhaustive()
    }
}

/// Puts the desktop back however the capture ends, a dropped request included.
struct Ending<'a> {
    capture: &'a ScreenCapture,
    host: Arc<dyn ScreenHost>,
}

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        *self.capture.session() = None;
        self.host.finish();
    }
}

impl ScreenCapture {
    /// Gives the flow its window system. A server has none, and says capture is unavailable.
    pub fn set_host(&self, host: Arc<dyn ScreenHost>) {
        let _ = self.host.set(host);
    }

    fn session(&self) -> MutexGuard<'_, Option<Session>> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs one capture to its end. A second request while one waits is canceled at once.
    pub async fn capture(&self) -> Outcome {
        let Some(host) = self.host.get().cloned() else {
            return Outcome::Unavailable;
        };
        let (choose, chosen) = oneshot::channel();
        {
            let mut session = self.session();
            if session.is_some() {
                return Outcome::Canceled;
            }
            *session = Some(Session {
                frames: Vec::new(),
                ready: HashSet::new(),
                choice: Some(choose),
            });
        }
        let ending = Ending {
            capture: self,
            host: Arc::clone(&host),
        };
        let outcome = self.run(&host, chosen).await;
        drop(ending);
        outcome
    }

    async fn run(&self, host: &Arc<dyn ScreenHost>, chosen: oneshot::Receiver<Choice>) -> Outcome {
        let grabbing = Arc::clone(host);
        let grabbed = tokio::task::spawn_blocking(move || {
            let frames = grabbing.grab()?;
            let pngs: Option<Vec<_>> = frames.iter().map(|f| png(&f.image).map(Arc::new)).collect();
            let pngs = pngs.ok_or_else(|| GrabError::Unavailable("encoding failed".into()))?;
            Ok::<_, GrabError>((frames, pngs))
        })
        .await;
        let (frames, pngs) = match grabbed {
            Ok(Ok((frames, pngs))) if !frames.is_empty() => (frames, pngs),
            Ok(Err(GrabError::NeedsPermission)) => return Outcome::NeedsPermission,
            _ => return Outcome::Unavailable,
        };
        let count = frames.len();
        let settled = {
            let mut session = self.session();
            session.as_mut().is_none_or(|session| {
                session.frames = pngs;
                session.choice.is_none()
            })
        };
        // A program may have settled it already, while the frames were taken.
        if !settled {
            let displays: Vec<Display> = frames.iter().map(|f| f.display).collect();
            if host.open_overlays(&displays).is_err() {
                return Outcome::Unavailable;
            }
            let _ = tokio::time::timeout(OVERLAY_PAINT_WAIT, self.all_painted(count)).await;
            host.show_overlays();
        }
        let Ok(choice) = chosen.await else {
            return Outcome::Canceled;
        };
        match tokio::task::spawn_blocking(move || crop(&frames, choice)).await {
            Ok(Some(png)) => Outcome::Captured(png),
            _ => Outcome::Canceled,
        }
    }

    async fn all_painted(&self, count: usize) {
        loop {
            let painted = self.painted.notified();
            if self
                .session()
                .as_ref()
                .is_none_or(|s| s.ready.len() >= count || s.choice.is_none())
            {
                return;
            }
            painted.await;
        }
    }

    /// The frozen display under overlay `overlay`, as PNG.
    #[must_use]
    pub fn frame(&self, overlay: u32) -> Option<Arc<Vec<u8>>> {
        self.session()
            .as_ref()?
            .frames
            .get(overlay as usize)
            .cloned()
    }

    /// Overlay `overlay` has painted its frame.
    pub fn painted(&self, overlay: u32) {
        if let Some(session) = self.session().as_mut()
            && (overlay as usize) < session.frames.len()
        {
            session.ready.insert(overlay);
        }
        self.painted.notify_waiters();
    }

    /// Settles the waiting capture. Returns `false` when none is waiting.
    pub fn choose(&self, choice: Choice) -> bool {
        let sender = self.session().as_mut().and_then(|s| s.choice.take());
        let accepted = sender.is_some_and(|sender| sender.send(choice).is_ok());
        // Overlays that have not painted no longer matter.
        self.painted.notify_waiters();
        accepted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn region(x: f64, y: f64, width: f64, height: f64, view: (f64, f64)) -> Region {
        Region {
            x,
            y,
            width,
            height,
            view_width: view.0,
            view_height: view.1,
        }
    }

    #[test]
    fn maps_a_region_to_frame_pixels_at_any_scale() {
        let rect = |x, y, width, height| {
            Some(PixelRect {
                x,
                y,
                width,
                height,
            })
        };
        // 125%: a 1536 by 864 overlay over a 1920 by 1080 frame.
        let view = (1536.0, 864.0);
        assert_eq!(
            region_pixels(region(8.0, 8.0, 100.0, 40.0, view), 1920, 1080),
            rect(10, 10, 125, 50)
        );
        // Dragged up and to the left, and past the edges.
        assert_eq!(
            region_pixels(region(100.0, 100.0, -200.0, -200.0, view), 1920, 1080),
            rect(0, 0, 125, 125)
        );
        assert_eq!(
            region_pixels(region(2000.0, 0.0, 50.0, 50.0, view), 1920, 1080),
            None
        );
        assert_eq!(
            region_pixels(region(0.0, 0.0, f64::NAN, 5.0, view), 1920, 1080),
            None
        );
        assert_eq!(
            region_pixels(region(0.0, 0.0, 5.0, 5.0, (0.0, 0.0)), 1920, 1080),
            None
        );
    }

    #[test]
    fn matches_a_display_listed_in_physical_or_logical_units() {
        let screens = [
            Screen {
                x: 0,
                y: 0,
                scale: 2.0,
            },
            Screen {
                x: 3840,
                y: 0,
                scale: 1.0,
            },
        ];
        let at = |x| Display {
            x,
            y: 0,
            width: 1920,
            height: 1080,
            primary: false,
        };
        assert_eq!(matching_screen(at(0), &screens), Some(0));
        assert_eq!(matching_screen(at(3840), &screens), Some(1));
        assert_eq!(matching_screen(at(1920), &screens), Some(0));
        assert_eq!(matching_screen(at(0), &[]), None);
    }

    /// Two displays; the second one is primary and each pixel says which display it is.
    #[derive(Default)]
    struct FakeHost {
        opened: AtomicUsize,
        finished: AtomicUsize,
        refuse: bool,
    }

    impl ScreenHost for FakeHost {
        fn grab(&self) -> Result<Vec<Frame>, GrabError> {
            if self.refuse {
                return Err(GrabError::NeedsPermission);
            }
            Ok([(0_u8, false), (1, true)]
                .into_iter()
                .map(|(n, primary)| Frame {
                    display: Display {
                        x: i32::from(n) * 40,
                        y: 0,
                        width: 40,
                        height: 20,
                        primary,
                    },
                    image: RgbaImage::from_pixel(40, 20, image::Rgba([n, 0, 0, 255])),
                })
                .collect())
        }

        fn open_overlays(&self, displays: &[Display]) -> Result<(), GrabError> {
            self.opened.fetch_add(displays.len(), Ordering::SeqCst);
            Ok(())
        }

        fn show_overlays(&self) {}

        fn finish(&self) {
            self.finished.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn capture_with(host: &Arc<FakeHost>) -> Arc<ScreenCapture> {
        let capture = Arc::new(ScreenCapture::default());
        capture.set_host(Arc::clone(host) as Arc<dyn ScreenHost>);
        capture
    }

    async fn overlays_up(capture: &ScreenCapture) {
        while capture.frame(1).is_none() {
            tokio::task::yield_now().await;
        }
    }

    fn decoded(outcome: Outcome) -> RgbaImage {
        let Outcome::Captured(bytes) = outcome else {
            panic!("expected a capture, got {outcome:?}");
        };
        image::load_from_memory(&bytes).expect("png").to_rgba8()
    }

    #[tokio::test]
    async fn crops_the_display_the_region_was_dragged_on() {
        let host = Arc::new(FakeHost::default());
        let capture = capture_with(&host);
        let running = tokio::spawn({
            let capture = Arc::clone(&capture);
            async move { capture.capture().await }
        });
        overlays_up(&capture).await;
        assert_eq!(capture.capture().await, Outcome::Canceled);
        capture.painted(0);
        capture.painted(1);
        assert!(capture.choose(Choice::Region {
            overlay: 0,
            region: region(0.0, 0.0, 10.0, 5.0, (40.0, 20.0)),
        }));
        let image = decoded(running.await.expect("capture"));
        assert_eq!((image.width(), image.height()), (10, 5));
        assert_eq!(image.get_pixel(0, 0).0[0], 0);
        assert_eq!(host.opened.load(Ordering::SeqCst), 2);
        assert_eq!(host.finished.load(Ordering::SeqCst), 1);
        assert!(capture.frame(0).is_none());
        assert!(!capture.choose(Choice::Cancel));
    }

    #[tokio::test]
    async fn a_whole_screen_without_an_overlay_is_the_primary_display() {
        let host = Arc::new(FakeHost::default());
        let capture = capture_with(&host);
        let running = tokio::spawn({
            let capture = Arc::clone(&capture);
            async move { capture.capture().await }
        });
        overlays_up(&capture).await;
        assert!(capture.choose(Choice::Screen { overlay: None }));
        assert_eq!(
            decoded(running.await.expect("capture")).get_pixel(0, 0).0[0],
            1
        );
    }

    #[tokio::test]
    async fn brings_the_app_back_when_the_request_is_dropped_or_refused() {
        let host = Arc::new(FakeHost::default());
        let capture = capture_with(&host);
        let running = tokio::spawn({
            let capture = Arc::clone(&capture);
            async move { capture.capture().await }
        });
        overlays_up(&capture).await;
        running.abort();
        let _ = running.await;
        assert_eq!(host.finished.load(Ordering::SeqCst), 1);
        assert!(capture.frame(0).is_none());

        let refusing = Arc::new(FakeHost {
            refuse: true,
            ..FakeHost::default()
        });
        assert_eq!(
            capture_with(&refusing).capture().await,
            Outcome::NeedsPermission
        );
        assert_eq!(refusing.finished.load(Ordering::SeqCst), 1);
        assert_eq!(
            ScreenCapture::default().capture().await,
            Outcome::Unavailable
        );
    }
}
