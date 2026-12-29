//! The overlay over each display while a screenshot is chosen: the frozen screen, dimmed,
//! under a crosshair, with a small toolbar. Each overlay has its own state.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use inkling_rune_kit::{InklingThemeMode, InklingTokens, kit, sized};
use inkling_screenshots::capture::{Choice, Region, region_pixels};
use rune::{Color, Cursor, Cx, Drag, El, Key, KeyEvent, Phase, Pixels, SurfaceFit, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

/// A drag smaller than this either way is a click, which saves nothing.
const CLICK_SLOP: f32 = 4.0;
const DIM_ALPHA: f32 = 0.45;
const LABEL_WIDTH: f32 = 110.0;
const LABEL_HEIGHT: f32 = 24.0;

/// Settles the capture that is waiting on this overlay.
pub type Settle = Arc<dyn Fn(Choice) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Selection {
    start: (f32, f32),
    end: (f32, f32),
    view: (f32, f32),
}

impl Selection {
    /// Left, top, width and height, kept on the overlay.
    fn rect(self) -> [f32; 4] {
        let x = |v: f32| v.clamp(0.0, self.view.0);
        let y = |v: f32| v.clamp(0.0, self.view.1);
        let (left, right) = (
            x(self.start.0.min(self.end.0)),
            x(self.start.0.max(self.end.0)),
        );
        let (top, bottom) = (
            y(self.start.1.min(self.end.1)),
            y(self.start.1.max(self.end.1)),
        );
        [left, top, right - left, bottom - top]
    }

    fn is_a_region(self) -> bool {
        let [_, _, width, height] = self.rect();
        width >= CLICK_SLOP && height >= CLICK_SLOP
    }

    fn region(self) -> Region {
        let [x, y, width, height] = self.rect();
        Region {
            x: f64::from(x),
            y: f64::from(y),
            width: f64::from(width),
            height: f64::from(height),
            view_width: f64::from(self.view.0),
            view_height: f64::from(self.view.1),
        }
    }
}

pub struct ScreenshotOverlay {
    /// Which display, in the order they were grabbed.
    index: u32,
    frame: Pixels,
    drag: Option<Selection>,
    /// The overlay the pointer is over, shared by all of them.
    pointed: Arc<AtomicU32>,
    settle: Settle,
    no_overlay: Arc<AtomicBool>,
}

impl std::fmt::Debug for ScreenshotOverlay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScreenshotOverlay")
            .field("index", &self.index)
            .field("drag", &self.drag)
            .finish_non_exhaustive()
    }
}

impl ScreenshotOverlay {
    #[must_use]
    pub fn new(
        index: u32,
        frame: Pixels,
        pointed: Arc<AtomicU32>,
        settle: Settle,
        no_overlay: Arc<AtomicBool>,
    ) -> Self {
        Self {
            index,
            frame,
            drag: None,
            pointed,
            settle,
            no_overlay,
        }
    }

    /// The window system could not put this overlay on screen, so nothing can be chosen.
    pub fn unavailable(&mut self) {
        self.no_overlay.store(true, Ordering::Relaxed);
        self.cancel();
    }

    pub fn whole_screen(&mut self) {
        (self.settle)(Choice::Screen {
            overlay: Some(self.index),
        });
    }

    pub fn cancel(&mut self) {
        (self.settle)(Choice::Cancel);
    }

    fn save_region(&mut self, selection: Selection) {
        (self.settle)(Choice::Region {
            overlay: self.index,
            region: selection.region(),
        });
    }

    /// One step of a drag, in the overlay's points.
    pub fn drag_to(&mut self, phase: Phase, start: (f32, f32), now: (f32, f32), view: (f32, f32)) {
        let selection = Selection {
            start,
            end: now,
            view,
        };
        self.pointed.store(self.index, Ordering::Relaxed);
        match phase {
            Phase::Down | Phase::Move => self.drag = Some(selection),
            // A drag already settled or abandoned leaves nothing to save.
            Phase::Up => {
                if self.drag.take().is_some() && selection.is_a_region() {
                    self.save_region(selection);
                }
            }
        }
    }

    /// Space saves the screen under the pointer, Enter the region being dragged, and Escape
    /// nothing.
    pub fn on_key(&mut self, key: &Key) -> bool {
        match key {
            Key::Escape => self.cancel(),
            Key::Text(typed) if typed == " " => (self.settle)(Choice::Screen {
                overlay: Some(self.pointed.load(Ordering::Relaxed)),
            }),
            Key::Enter => {
                if let Some(selection) = self.drag.filter(|s| s.is_a_region()) {
                    self.drag = None;
                    self.save_region(selection);
                }
            }
            _ => return false,
        }
        true
    }
}

/// The overlay's key handler, in the shape an overlay wants.
pub fn screenshot_overlay_key(s: &mut ScreenshotOverlay, ev: &KeyEvent, _: &mut rune::Tx) -> bool {
    s.on_key(&ev.key)
}

/// The frozen screen, dimmed everywhere but the region being dragged, which is framed dark
/// outside light so it reads on any screen.
fn backdrop(s: &ScreenshotOverlay, width: f32, height: f32) -> El {
    let shade = |key: &'static str, left: f32, top: f32, wide: f32, tall: f32| {
        el().key(key)
            .absolute(left, top)
            .size(wide.max(0.0), tall.max(0.0))
            .fill(Color::BLACK.alpha(DIM_ALPHA))
    };
    let frame = el()
        .key("screenshot-frame")
        .absolute(0.0, 0.0)
        .size(width, height)
        .pixels_fit(&s.frame, SurfaceFit::Fill);
    let base = el().absolute(0.0, 0.0).size(width, height).child(frame);
    let Some([left, top, wide, tall]) = s
        .drag
        .map(Selection::rect)
        .filter(|[_, _, wide, tall]| *wide > 0.0 && *tall > 0.0)
    else {
        return base.child(shade("shade", 0.0, 0.0, width, height));
    };
    let (right, bottom) = (left + wide, top + tall);
    base.child(shade("shade-top", 0.0, 0.0, width, top))
        .child(shade("shade-bottom", 0.0, bottom, width, height - bottom))
        .child(shade("shade-left", 0.0, top, left, tall))
        .child(shade("shade-right", right, top, width - right, tall))
        .child(
            el().absolute(left - 2.0, top - 2.0)
                .size(wide + 4.0, tall + 4.0)
                .border(1.0, Color::BLACK.alpha(0.7)),
        )
        .child(
            el().key("screenshot-selection")
                .absolute(left - 1.0, top - 1.0)
                .size(wide + 2.0, tall + 2.0)
                .border(1.0, Color::WHITE),
        )
}

/// The region's size in pixels, beside the corner being dragged and kept on the screen.
fn size_label(s: &ScreenshotOverlay, width: f32, height: f32, k: &Kit) -> Option<El> {
    let selection = s.drag?;
    let (frame_width, frame_height) = s.frame.size();
    let pixels = region_pixels(selection.region(), frame_width, frame_height)?;
    let [left, top, wide, tall] = selection.rect();
    let corner_x = if selection.end.0 >= selection.start.0 {
        left + wide
    } else {
        left
    };
    let corner_y = if selection.end.1 >= selection.start.1 {
        top + tall
    } else {
        top
    };
    let t = k.ext::<InklingTokens>();
    Some(
        row()
            .key("screenshot-size")
            .absolute(
                (corner_x + 8.0).min(width - LABEL_WIDTH).max(0.0),
                (corner_y + 8.0).min(height - LABEL_HEIGHT).max(0.0),
            )
            .size(LABEL_WIDTH, LABEL_HEIGHT)
            .center()
            .radius(6.0)
            .fill(t.raised)
            .child(
                text(format!("{} × {}", pixels.width, pixels.height))
                    .font(sized(k.ty.small_medium, 12.0))
                    .color(t.ink_strong),
            ),
    )
}

fn toolbar(k: &Kit) -> El {
    let t = k.ext::<InklingTokens>();
    row()
        .key("screenshot-toolbar")
        .gap(10.0)
        .items_center()
        .padding(8.0)
        .radius(12.0)
        .fill(t.surface)
        .border(1.0, t.border_strong)
        .child(
            text("Drag to save a region")
                .font(sized(k.ty.small, 12.5))
                .color(t.muted),
        )
        .child(
            Button::new("Whole screen")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Regular)
                .on_press(ScreenshotOverlay::whole_screen)
                .build(k)
                .key("screenshot-save"),
        )
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .on_press(ScreenshotOverlay::cancel)
                .build(k)
                .key("screenshot-cancel"),
        )
}

#[must_use]
pub fn screenshot_overlay_view(s: &ScreenshotOverlay, cx: &mut Cx<ScreenshotOverlay>) -> El {
    // Always the dark kit: the toolbar sits on a dimmed screen whatever the theme.
    let k = kit(InklingThemeMode::Dark);
    let (width, height) = cx.window_size();
    let index = s.index;

    // The pointer's surface, over the picture and under the toolbar.
    let surface = el()
        .key("screenshot-surface")
        .label("Drag to choose a region")
        .absolute(0.0, 0.0)
        .size(width, height)
        .cursor(Cursor::Crosshair)
        .on_pointer_move_local(move |s: &mut ScreenshotOverlay, _, _| {
            s.pointed.store(index, Ordering::Relaxed);
        })
        .on_drag(|s: &mut ScreenshotOverlay, d: &mut Drag, _| {
            s.drag_to(d.phase, (d.start_x, d.start_y), (d.x, d.y), (d.w, d.h));
        });

    el().key("screenshot-overlay")
        .size(width, height)
        .child(backdrop(s, width, height))
        .child(surface)
        .children(size_label(s, width, height, &k))
        .child(
            row()
                .absolute(0.0, 20.0)
                .w(width)
                .justify_center()
                .child(toolbar(&k)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn overlay() -> (ScreenshotOverlay, Arc<Mutex<Vec<Choice>>>) {
        let chosen = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&chosen);
        let overlay = ScreenshotOverlay::new(
            1,
            Pixels::from_rgba(2, 2, vec![255; 16]),
            Arc::new(AtomicU32::new(0)),
            Arc::new(move |choice| seen.lock().expect("lock").push(choice)),
            Arc::new(AtomicBool::new(false)),
        );
        (overlay, chosen)
    }

    fn drag(overlay: &mut ScreenshotOverlay, from: (f32, f32), to: (f32, f32)) {
        let view = (100.0, 80.0);
        overlay.drag_to(Phase::Down, from, from, view);
        overlay.drag_to(Phase::Move, from, to, view);
        overlay.drag_to(Phase::Up, from, to, view);
    }

    #[test]
    fn a_drag_saves_its_region_and_a_click_saves_nothing() {
        let (mut overlay, chosen) = overlay();
        drag(&mut overlay, (10.0, 10.0), (12.0, 11.0));
        assert!(chosen.lock().expect("lock").is_empty());
        // Up and to the left, past the edge.
        drag(&mut overlay, (50.0, 40.0), (-20.0, 10.0));
        assert_eq!(
            *chosen.lock().expect("lock"),
            [Choice::Region {
                overlay: 1,
                region: Region {
                    x: 0.0,
                    y: 10.0,
                    width: 50.0,
                    height: 30.0,
                    view_width: 100.0,
                    view_height: 80.0,
                },
            }]
        );
    }

    #[test]
    fn keys_save_or_cancel() {
        let (mut overlay, chosen) = overlay();
        // Enter without a region does nothing.
        overlay.on_key(&Key::Enter);
        assert!(chosen.lock().expect("lock").is_empty());
        // Space saves the screen under the pointer, which may be another overlay's.
        overlay.on_key(&Key::Text(" ".into()));
        overlay.on_key(&Key::Escape);
        assert_eq!(
            *chosen.lock().expect("lock"),
            [Choice::Screen { overlay: Some(0) }, Choice::Cancel]
        );
        // Enter mid-drag saves, and letting go afterwards saves nothing more.
        chosen.lock().expect("lock").clear();
        let view = (100.0, 80.0);
        overlay.drag_to(Phase::Down, (0.0, 0.0), (0.0, 0.0), view);
        overlay.drag_to(Phase::Move, (0.0, 0.0), (20.0, 20.0), view);
        overlay.on_key(&Key::Enter);
        overlay.drag_to(Phase::Up, (0.0, 0.0), (30.0, 30.0), view);
        assert_eq!(chosen.lock().expect("lock").len(), 1);
    }
}
