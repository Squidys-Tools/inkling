//! Stateful Blot `FigureEngine` sampling body outlines, eyes, and notification discs.

#![allow(
    clippy::cast_precision_loss,
    clippy::similar_names,
    clippy::too_many_lines
)]

use super::motion::{
    Placed, blend_expression, blend_pose, clamp, ease_out, eye_places, figure_blink_scale,
    keep_inside, lerp, lerp_look, lid_at, radius_at, rest_life, state_pose,
};
use super::tables::{expression_def, face_offset_for, tables};
use super::types::{
    ExpressionDef, FIGURE_FACE_MORPH, FIGURE_FRAME_FLOATS, FIGURE_LOOK_MORPH, FIGURE_R,
    FIGURE_SAMPLES, FigureExpressionId, FigureLook, FigureStateId, Gaze, NO_LOOK, Pose,
};

/// Pure-Rust stateful `FigureEngine` with 1:1 mathematical parity to Inkling's Blot mascot.
#[derive(Debug, Clone)]
pub struct FigureEngine {
    cur: FigureStateId,
    prev: Option<FigureStateId>,
    frozen: Option<Pose>,
    t_cur: f64,
    t_prev: f64,
    blink_at: f64,
    expr: Option<ExpressionDef>,
    expr_prev: Option<ExpressionDef>,
    expr_at: f64,
    look: FigureLook,
    look_prev: FigureLook,
    look_at: f64,
}

impl FigureEngine {
    #[must_use]
    pub const fn new(state: FigureStateId, expr: Option<FigureExpressionId>) -> Self {
        Self {
            cur: state,
            prev: None,
            frozen: None,
            t_cur: 0.0,
            t_prev: 0.0,
            blink_at: -10.0,
            expr: match expr {
                Some(id) => Some(expression_def(id)),
                None => None,
            },
            expr_prev: None,
            expr_at: -10.0,
            look: NO_LOOK,
            look_prev: NO_LOOK,
            look_at: -10.0,
        }
    }

    pub fn set_expression(&mut self, expr: Option<FigureExpressionId>, now: f64) {
        let cur_id = self.expr.map(|e| e.id);
        if cur_id == expr {
            return;
        }
        self.expr_prev = self.expr;
        self.expr = expr.map(expression_def);
        self.expr_at = now;
    }

    pub fn set_look(&mut self, look: Option<FigureLook>, now: f64) {
        if let Some(l) = look
            && !(l.yaw + l.pitch + l.mix + l.wander).is_finite()
        {
            return;
        }
        self.look_prev = self.look_at_time(now);
        self.look = look.unwrap_or(NO_LOOK);
        self.look_at = now;
    }

    pub fn set_state(&mut self, id: FigureStateId, now: f64) {
        if id == self.cur {
            return;
        }
        let mid_morph = self.prev.is_some() && (now - self.t_cur) < self.cur.morph();
        self.frozen = if mid_morph {
            Some(self.blended_pose(now, self.expr_at_time(now)))
        } else {
            None
        };
        self.prev = Some(self.cur);
        self.t_prev = self.t_cur;
        self.cur = id;
        self.t_cur = now;
        if id.blink_in() {
            self.blink_at = now;
        }
    }

    /// Whether the eyes are part way through a blink at `now`, a poor frame to rest on.
    #[must_use]
    pub fn mid_blink(now: f64) -> bool {
        lid_at(now) < 1.0
    }

    /// Samples the figure at time `now` and writes [`FIGURE_FRAME_FLOATS`] `f64`s into `out`.
    pub fn sample_into_slice(&self, now: f64, out: &mut [f64]) -> usize {
        if out.len() < FIGURE_FRAME_FLOATS {
            return 0;
        }
        let tbl = tables();
        let expr = self.expr_at_time(now);
        let since = now - self.t_cur;
        let morphing = since < self.cur.morph() && (self.frozen.is_some() || self.prev.is_some());
        let ratio = if morphing {
            ease_out(clamp(since / self.cur.morph(), 0.0, 1.0))
        } else {
            1.0
        };
        let pose = self.blended_pose(now, expr);
        let mut offset = self.face_offset(now, self.cur);
        if morphing && let Some(prev) = self.prev {
            let before = self.face_offset(now, prev);
            offset = (
                lerp(before.0, offset.0, ratio),
                lerp(before.1, offset.1, ratio),
            );
        }

        let look = self.look_at_time(now);
        let life = rest_life(now, look.wander);
        let gaze = Gaze {
            yaw: lerp(pose.gaze.yaw, look.yaw, look.mix) + life.d_yaw,
            pitch: lerp(pose.gaze.pitch, look.pitch, look.mix) + life.d_pitch,
            roll: pose.gaze.roll + life.d_roll,
        };
        let forced = clamp((now - self.blink_at) / 0.2, 0.0, 1.0);
        let forced_lid = if forced < 1.0 {
            (forced * 2.0 - 1.0).abs()
        } else {
            1.0
        };
        let lid = lid_at(now).min(forced_lid);

        let b = &pose.body;
        let cx = b.cx + life.drift_x;
        let cy = b.cy + life.drift_y;
        let sy = b.sy * life.breath;
        let (sr, cr) = b.rot.sin_cos();

        for i in 0..FIGURE_SAMPLES {
            let x = b.radii[i] * tbl.cos[i];
            let y = b.radii[i] * tbl.sin[i];
            out[2 * i] = ((x * cr - y * sr) * b.sx + cx) * FIGURE_R;
            out[2 * i + 1] = ((x * sr + y * cr) * sy + cy) * FIGURE_R;
        }

        let reach = |x: f64, y: f64| -> f64 {
            if self.cur.steady_face() {
                1.0
            } else {
                radius_at(&b.radii, y.atan2(x) - b.rot)
            }
        };

        let mut placed = [Placed::ZERO; 2];
        let mut placed_len = 0_usize;
        let places = eye_places(gaze, FIGURE_R, pose.split);
        for (i, e) in places.iter().enumerate() {
            if e.depth <= 0.02 {
                continue;
            }
            let shape = pose.eyes[i];
            let (sp, cp) = shape.tilt.to_radians().sin_cos();
            let fit = reach(e.x, e.y);
            placed[placed_len] = Placed {
                w: shape.w * FIGURE_R,
                h: shape.h * FIGURE_R,
                ax: e.a * cp + e.c * sp,
                ay: e.b * cp + e.d * sp,
                cx: -e.a * sp + e.c * cp,
                cy: -e.b * sp + e.d * cp,
                k: figure_blink_scale(lid.min(shape.open)),
                x: e.x * fit + (life.drift_x + offset.0) * FIGURE_R,
                y: e.y * fit + (life.drift_y + offset.1) * FIGURE_R,
                alpha: clamp(e.depth / 0.12, 0.0, 1.0),
            };
            placed_len += 1;
        }
        let placed_slice = &mut placed[..placed_len];
        if self.cur.steady_face() {
            keep_inside(
                placed_slice,
                b,
                (b.cx + life.drift_x) * FIGURE_R,
                (b.cy + life.drift_y) * FIGURE_R,
            );
        }

        let eye_base = FIGURE_SAMPLES * 2;
        out[eye_base] = placed_slice.len() as f64;
        for idx in 0..2 {
            let slot = eye_base + 1 + idx * 13;
            if let Some(p) = placed_slice.get(idx) {
                let r = p.w.min(p.h) / 2.0;
                let rx = p.ax.abs() * (p.w / 2.0 - r)
                    + p.cx.abs() * (p.h / 2.0 - r)
                    + r * p.ax.hypot(p.cx);
                let ry = p.ay.abs() * (p.w / 2.0 - r)
                    + p.cy.abs() * (p.h / 2.0 - r)
                    + r * p.ay.hypot(p.cy);
                out[slot] = p.ax;
                out[slot + 1] = p.ay * p.k;
                out[slot + 2] = p.cx;
                out[slot + 3] = p.cy * p.k;
                out[slot + 4] = p.x;
                out[slot + 5] = p.y;
                out[slot + 6] = p.w;
                out[slot + 7] = p.h;
                out[slot + 8] = p.alpha;
                out[slot + 9] = p.x - rx;
                out[slot + 10] = p.y - ry;
                out[slot + 11] = p.x + rx;
                out[slot + 12] = p.y + ry;
            } else {
                out[slot..slot + 13].fill(0.0);
            }
        }

        let disc_base = eye_base + 1 + 2 * 13;
        if let Some(notif) = pose.notif {
            let fit = reach(notif.x, notif.y);
            let x = (notif.x * fit + life.drift_x) * FIGURE_R;
            let y = (notif.y * fit + life.drift_y) * FIGURE_R;
            out[disc_base] = 1.0;
            out[disc_base + 1] = x;
            out[disc_base + 2] = y;
            out[disc_base + 3] = notif.r * FIGURE_R;
            out[disc_base + 4] = 1.0;
            out[disc_base + 5] = x;
            out[disc_base + 6] = y;
            out[disc_base + 7] = notif.notch * FIGURE_R;
        } else {
            out[disc_base..disc_base + 8].fill(0.0);
        }

        FIGURE_FRAME_FLOATS
    }

    fn expr_at_time(&self, now: f64) -> Option<ExpressionDef> {
        let to = self.expr?;
        let Some(from) = self.expr_prev else {
            return Some(to);
        };
        let k = (now - self.expr_at) / FIGURE_FACE_MORPH;
        if k >= 1.0 {
            return Some(to);
        }
        Some(blend_expression(from, to, ease_out(clamp(k, 0.0, 1.0))))
    }

    fn look_at_time(&self, now: f64) -> FigureLook {
        let k = (now - self.look_at) / FIGURE_LOOK_MORPH;
        if k >= 1.0 {
            return self.look;
        }
        lerp_look(self.look_prev, self.look, ease_out(clamp(k, 0.0, 1.0)))
    }

    fn posed(state: FigureStateId, t: f64, expr: Option<ExpressionDef>) -> Pose {
        let mut pose = state_pose(state, t);
        if state.rest_body() {
            pose.body.radii = tables().splash;
        }
        if state.takes_face()
            && let Some(e) = expr
        {
            pose.gaze = e.gaze;
            pose.split = e.split;
            pose.eyes = e.eyes;
        }
        pose
    }

    fn blended_pose(&self, now: f64, expr: Option<ExpressionDef>) -> Pose {
        let pose = Self::posed(self.cur, (now - self.t_cur).max(0.0), expr);
        let since = now - self.t_cur;
        if since >= self.cur.morph() {
            return pose;
        }
        let origin = self.frozen.or_else(|| {
            self.prev
                .map(|prev| Self::posed(prev, (now - self.t_prev).max(0.0), expr))
        });
        let Some(origin) = origin else {
            return pose;
        };
        blend_pose(
            &origin,
            &pose,
            ease_out(clamp(since / self.cur.morph(), 0.0, 1.0)),
        )
    }

    fn face_offset(&self, now: f64, state: FigureStateId) -> (f64, f64) {
        let to = face_offset_for(state, self.expr.map(|e| e.id));
        let from = face_offset_for(state, self.expr_prev.map(|e| e.id));
        if (to.0 - from.0).abs() < f64::EPSILON && (to.1 - from.1).abs() < f64::EPSILON {
            return to;
        }
        let k = (now - self.expr_at) / FIGURE_FACE_MORPH;
        if k >= 1.0 {
            return to;
        }
        let t = ease_out(clamp(k, 0.0, 1.0));
        (lerp(from.0, to.0, t), lerp(from.1, to.1, t))
    }
}
