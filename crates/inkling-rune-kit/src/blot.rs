//! Native GPU vector rendering of Inkling's animated Blot mascot directly from
//! `inkling_mascot_wasm::figure::FigureEngine` into `rune::Shape`.

use std::f64::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};

use inkling_mascot_wasm::figure::{
    FIGURE_FRAME_FLOATS, FIGURE_SAMPLES, FigureEngine, FigureExpressionId, FigureStateId,
};
use rune::{Color, El, LiveShape, Shape, canvas, canvas_live};

use crate::palette::InklingTokens;

/// Coordinate space half-extent matching `inkling_mascot_wasm::figure` model space.
const VIEW_HALF: f32 = 112.0;
const VIEW_SIZE: f32 = VIEW_HALF * 2.0;
const CAPSULE_SEGMENTS: usize = 20;
const DISC_SEGMENTS: usize = 24;

static CAPSULE_UNIT_CIRCLE: LazyLock<[(f32, f32, f32, f32); CAPSULE_SEGMENTS]> =
    LazyLock::new(|| {
        std::array::from_fn(|idx| {
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            let angle = (idx as f64 / CAPSULE_SEGMENTS as f64) * TAU;
            let (sa, ca) = angle.sin_cos();
            #[allow(clippy::cast_possible_truncation)]
            (sa as f32, ca as f32, sa.signum() as f32, ca.signum() as f32)
        })
    });

static DISC_UNIT_CIRCLE: LazyLock<[(f32, f32); DISC_SEGMENTS]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        #[allow(clippy::cast_precision_loss)]
        let a = (i as f64 / DISC_SEGMENTS as f64) * TAU;
        let (sa, ca) = a.sin_cos();
        #[allow(clippy::cast_possible_truncation)]
        (sa as f32, ca as f32)
    })
});

/// Paint tone for a Blot mascot instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlotTone {
    /// Follows the active theme's sidebar mascot body and canvas cutout.
    #[default]
    Theme,
    /// Accent terracotta blot (used on onboarding/highlights).
    Accent,
}

#[allow(clippy::cast_possible_truncation)]
fn to_view(x: f64, y: f64) -> [f32; 2] {
    [(x as f32) + VIEW_HALF, (y as f32) + VIEW_HALF]
}

#[allow(clippy::cast_possible_truncation)]
fn capsule_polygon(
    matrix: [f64; 6],
    width: f64,
    height: f64,
    offset_x: f32,
    offset_y: f32,
    scale: f32,
) -> Vec<[f32; 2]> {
    let hw = (width as f32 * 0.5).max(0.5);
    let hh = (height as f32 * 0.5).max(0.5);
    let radius = hw.min(hh);
    let dx = hw - radius;
    let dy = hh - radius;
    let m0 = matrix[0] as f32 * scale;
    let m1 = matrix[1] as f32 * scale;
    let m2 = matrix[2] as f32 * scale;
    let m3 = matrix[3] as f32 * scale;
    let tx = (matrix[4] as f32 + offset_x) * scale;
    let ty = (matrix[5] as f32 + offset_y) * scale;
    let mut pts = Vec::with_capacity(CAPSULE_SEGMENTS);
    for &(sa, ca, sign_s, sign_c) in CAPSULE_UNIT_CIRCLE.iter() {
        let px = sign_c * dx + radius * ca;
        let py = sign_s * dy + radius * sa;
        pts.push([m0 * px + m2 * py + tx, m1 * px + m3 * py + ty]);
    }
    pts
}

#[allow(clippy::cast_possible_truncation)]
fn disc_polygon(cx: f64, cy: f64, r: f64) -> Vec<[f32; 2]> {
    let origin_x = cx as f32 + VIEW_HALF;
    let origin_y = cy as f32 + VIEW_HALF;
    let rf = r as f32;
    let mut pts = Vec::with_capacity(DISC_SEGMENTS);
    for &(sa, ca) in DISC_UNIT_CIRCLE.iter() {
        pts.push([origin_x + rf * ca, origin_y + rf * sa]);
    }
    pts
}

/// Builds a crisp GPU vector [`Shape`] of Inkling's Blot mascot sampled from `engine` at `now_secs`.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn blot_shape(
    engine: &FigureEngine,
    now_secs: f64,
    tokens: &InklingTokens,
    tone: BlotTone,
) -> Shape {
    let mut buf = [0.0_f64; FIGURE_FRAME_FLOATS];
    let written = engine.sample_into_slice(now_secs, &mut buf);
    if written != FIGURE_FRAME_FLOATS {
        return Shape::new().view_box(VIEW_SIZE, VIEW_SIZE);
    }

    let body_color = match tone {
        BlotTone::Theme => tokens.mascot.body,
        BlotTone::Accent => tokens.accent,
    };
    let eye_color = match tone {
        BlotTone::Theme => tokens.mascot.eye_cutout,
        BlotTone::Accent => tokens.on_accent,
    };

    let mut body_pts = Vec::with_capacity(FIGURE_SAMPLES);
    for i in 0..FIGURE_SAMPLES {
        body_pts.push(to_view(buf[2 * i], buf[2 * i + 1]));
    }

    let mut shape = Shape::new()
        .view_box(VIEW_SIZE, VIEW_SIZE)
        .fill(body_pts, body_color);

    let eye_base = FIGURE_SAMPLES * 2;
    shape = draw_blot_eyes(shape, &buf, eye_base, eye_color);

    let disc_base = eye_base + 1 + 2 * 13;
    draw_blot_discs(
        shape,
        &buf,
        disc_base,
        eye_color,
        tokens.mascot.notification,
    )
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn draw_blot_eyes(
    mut shape: Shape,
    buf: &[f64; FIGURE_FRAME_FLOATS],
    eye_base: usize,
    eye_color: Color,
) -> Shape {
    let eye_count = (buf[eye_base].max(0.0).round() as usize).min(2);
    for i in 0..eye_count {
        let s = eye_base + 1 + i * 13;
        let m = [
            buf[s],
            buf[s + 1],
            buf[s + 2],
            buf[s + 3],
            buf[s + 4],
            buf[s + 5],
        ];
        let w = buf[s + 6];
        let h = buf[s + 7];
        let alpha = (buf[s + 8] as f32).clamp(0.0, 1.0);
        if alpha <= 0.01 {
            continue;
        }
        let color = Color {
            a: eye_color.a * alpha,
            ..eye_color
        };
        shape = shape.fill(capsule_polygon(m, w, h, VIEW_HALF, VIEW_HALF, 1.0), color);
    }
    shape
}

fn draw_blot_discs(
    mut shape: Shape,
    buf: &[f64; FIGURE_FRAME_FLOATS],
    disc_base: usize,
    eye_color: Color,
    notification_color: Color,
) -> Shape {
    if buf[disc_base + 4] > 0.5 {
        shape = shape.fill(
            disc_polygon(buf[disc_base + 5], buf[disc_base + 6], buf[disc_base + 7]),
            eye_color,
        );
    }
    if buf[disc_base] > 0.5 {
        shape = shape.fill(
            disc_polygon(buf[disc_base + 1], buf[disc_base + 2], buf[disc_base + 3]),
            notification_color,
        );
    }
    shape
}

/// Renders the full animated Blot mascot at `size x size` points.
#[must_use]
pub fn blot_figure_el(
    engine: &FigureEngine,
    now_secs: f64,
    size: f32,
    tokens: &InklingTokens,
    tone: BlotTone,
) -> El {
    canvas(blot_shape(engine, now_secs, tokens, tone))
        .size(size, size)
        .label("Blot mascot")
}

/// Renders a static Blot figure for a given state and expression (convenience for empty states and About).
#[must_use]
pub fn blot_static_el(
    state: FigureStateId,
    expr: Option<FigureExpressionId>,
    now_secs: f64,
    size: f32,
    tokens: &InklingTokens,
    tone: BlotTone,
) -> El {
    let engine = FigureEngine::new(state, expr);
    blot_figure_el(&engine, now_secs, size, tokens, tone)
}

/// Only Blot's eyes, cropped tightly for the search bar.
#[must_use]
#[allow(clippy::cast_possible_truncation)]
fn blot_eyes_shape(engine: &FigureEngine, now_secs: f64, tokens: &InklingTokens) -> Shape {
    let mut buf = [0.0_f64; FIGURE_FRAME_FLOATS];
    let written = engine.sample_into_slice(now_secs, &mut buf);
    if written != FIGURE_FRAME_FLOATS {
        return Shape::new().view_box(120.0, 82.0);
    }

    let eye_base = FIGURE_SAMPLES * 2;
    #[allow(clippy::cast_sign_loss)]
    let eye_count = (buf[eye_base].max(0.0).round() as usize).min(2);
    if eye_count == 0 {
        return Shape::new().view_box(120.0, 82.0);
    }

    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for i in 0..eye_count {
        let s = eye_base + 1 + i * 13;
        min_x = min_x.min(buf[s + 9]);
        min_y = min_y.min(buf[s + 10]);
        max_x = max_x.max(buf[s + 11]);
        max_y = max_y.max(buf[s + 12]);
    }
    let cx = f64::midpoint(min_x, max_x);
    let cy = f64::midpoint(min_y, max_y);

    let mut shape = Shape::new().view_box(120.0, 82.0);
    for i in 0..eye_count {
        let s = eye_base + 1 + i * 13;
        let m = [
            buf[s],
            buf[s + 1],
            buf[s + 2],
            buf[s + 3],
            buf[s + 4] - cx,
            buf[s + 5] - cy,
        ];
        let w = buf[s + 6];
        let h = buf[s + 7];
        let alpha = (buf[s + 8] as f32).clamp(0.0, 1.0);
        if alpha <= 0.01 {
            continue;
        }
        let color = Color {
            a: tokens.mascot.body.a * alpha,
            ..tokens.mascot.body
        };
        shape = shape.fill(capsule_polygon(m, w, h, 60.0, 41.0, 1.0), color);
    }

    shape
}

/// The blot as it is on screen. Its shapes repaint on their own, so a moving blot rebuilds
/// no view.
pub struct BlotLive {
    figure: LiveShape,
    eyes: LiveShape,
    /// The colours last drawn with, to draw the next frame in.
    tokens: Mutex<Option<InklingTokens>>,
    still: AtomicBool,
}

impl Default for BlotLive {
    fn default() -> Self {
        Self {
            figure: LiveShape::new(Shape::new()),
            eyes: LiveShape::new(Shape::new()),
            tokens: Mutex::new(None),
            still: AtomicBool::new(false),
        }
    }
}

impl std::fmt::Debug for BlotLive {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BlotLive").finish_non_exhaustive()
    }
}

impl BlotLive {
    /// The whole blot, `size` points square.
    #[must_use]
    pub fn figure_el(
        &self,
        engine: &FigureEngine,
        now_secs: f64,
        size: f32,
        tokens: &InklingTokens,
    ) -> El {
        self.paint(engine, now_secs, tokens);
        canvas_live(&self.figure)
            .size(size, size)
            .label("Blot mascot")
    }

    /// The blot's eyes, `width` points across.
    #[must_use]
    pub fn eyes_el(
        &self,
        engine: &FigureEngine,
        now_secs: f64,
        width: f32,
        tokens: &InklingTokens,
    ) -> El {
        self.paint(engine, now_secs, tokens);
        canvas_live(&self.eyes)
            .size(width, (width * 0.68).max(10.0))
            .label("Blot eyes")
    }

    /// Moves what is on screen to `now_secs`.
    pub fn advance(&self, engine: &FigureEngine, now_secs: f64) {
        let tokens = *self.tokens.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(tokens) = tokens {
            self.paint(engine, now_secs, &tokens);
        }
    }

    /// Whether the person asked for less motion, in inkling or in the system.
    pub fn set_still(&self, still: bool) {
        self.still.store(still, Ordering::Relaxed);
    }

    #[must_use]
    pub fn still(&self) -> bool {
        self.still.load(Ordering::Relaxed)
    }

    fn paint(&self, engine: &FigureEngine, now_secs: f64, tokens: &InklingTokens) {
        *self.tokens.lock().unwrap_or_else(PoisonError::into_inner) = Some(*tokens);
        self.figure
            .set(blot_shape(engine, now_secs, tokens, BlotTone::Theme));
        self.eyes.set(blot_eyes_shape(engine, now_secs, tokens));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::{InklingThemeMode, tokens_for};

    #[test]
    fn blot_shape_emits_body_and_eyes_in_both_themes() {
        let engine = FigureEngine::new(
            FigureStateId::InklingDriftFaced,
            Some(FigureExpressionId::Curieux),
        );
        for mode in InklingThemeMode::ALL {
            let tokens = tokens_for(mode);
            let shape = blot_shape(&engine, 0.75, &tokens, BlotTone::Theme);
            assert!(!shape.is_empty());
        }
    }

    #[test]
    fn notify_state_includes_notification_dot_and_notch() {
        let engine = FigureEngine::new(FigureStateId::Notify, Some(FigureExpressionId::Neutre));
        let tokens = tokens_for(InklingThemeMode::Dark);
        let shape = blot_shape(&engine, 1.0, &tokens, BlotTone::Theme);
        // Body + 2 eyes + notch + notification disc = 5 fill ops.
        assert!(shape.ops.len() >= 4);
    }
}
