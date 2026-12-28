use crate::frame::{
    BASE_RADIUS, BODY_SAMPLES, Disc, EyeTransform, FACE_MORPH_SECS, FLAT_FRAME_FLOATS,
    LOOK_MORPH_SECS, MascotFrame,
};
use crate::mood::{MascotFace, MascotPoseTarget, MascotStateId};
use std::f32::consts::TAU;
use std::sync::LazyLock;

/// Maximum per-frame delta integrated into physics so waking from a background tab stays smooth.
pub const MAX_DT_SECS: f32 = 0.05;
const BLINK_PERIOD_SECS: f32 = 4.6;
const BLINK_START_SECS: f32 = 4.44;
const INV_BLINK_WINDOW_SECS: f32 = 1.0 / 0.16;
const INV_FACE_MORPH_SECS: f32 = 1.0 / FACE_MORPH_SECS;
const INV_LOOK_MORPH_SECS: f32 = 1.0 / LOOK_MORPH_SECS;
const INV_GAZE_ALPHA_RANGE: f32 = 1.0 / 24.0;
const SAD_TILT_COS: f32 = 0.983_843_7;
const SAD_TILT_SIN: f32 = 0.179_029_57;

struct ContourBasis {
    cos_a: [f32; BODY_SAMPLES],
    sin_a: [f32; BODY_SAMPLES],
    sin_3a: [f32; BODY_SAMPLES],
    cos_3a: [f32; BODY_SAMPLES],
    cos_5a: [f32; BODY_SAMPLES],
    sin_5a: [f32; BODY_SAMPLES],
}

static CONTOUR_BASIS: LazyLock<ContourBasis> = LazyLock::new(|| {
    let mut cos_a = [0.0_f32; BODY_SAMPLES];
    let mut sin_a = [0.0_f32; BODY_SAMPLES];
    let mut sin_3a = [0.0_f32; BODY_SAMPLES];
    let mut cos_3a = [0.0_f32; BODY_SAMPLES];
    let mut cos_5a = [0.0_f32; BODY_SAMPLES];
    let mut sin_5a = [0.0_f32; BODY_SAMPLES];

    #[allow(clippy::cast_precision_loss)]
    let step = TAU / (BODY_SAMPLES as f32);
    for i in 0..BODY_SAMPLES {
        #[allow(clippy::cast_precision_loss)]
        let angle = (i as f32) * step;
        let (sa, ca) = angle.sin_cos();
        let (s3, c3) = (angle * 3.0).sin_cos();
        let (s5, c5) = (angle * 5.0).sin_cos();
        cos_a[i] = ca;
        sin_a[i] = sa;
        sin_3a[i] = s3;
        cos_3a[i] = c3;
        cos_5a[i] = c5;
        sin_5a[i] = s5;
    }

    ContourBasis {
        cos_a,
        sin_a,
        sin_3a,
        cos_3a,
        cos_5a,
        sin_5a,
    }
});

#[derive(Clone, Copy)]
struct BodyMotion {
    cx: f32,
    cy: f32,
    sx: f32,
    sy: f32,
    wobble: f32,
}

/// Deterministic, allocation-free mascot physics and contour evaluator designed to run
/// in a Web Worker (`OffscreenCanvas`) or WASM host completely off the UI main thread.
#[derive(Debug, Clone)]
pub struct MascotEngine {
    time_secs: f32,
    pose: MascotPoseTarget,
    morph_t: f32,
    look_yaw: f32,
    look_pitch: f32,
    target_yaw: f32,
    target_pitch: f32,
    look_mix: f32,
    target_look_mix: f32,
    blink_phase: f32,
    frame: MascotFrame,
}

impl Default for MascotEngine {
    fn default() -> Self {
        Self {
            time_secs: 0.0,
            pose: MascotPoseTarget {
                state: MascotStateId::InklingDrift,
                face: MascotFace::Calm,
            },
            morph_t: 1.0,
            look_yaw: 0.0,
            look_pitch: 0.0,
            target_yaw: 0.0,
            target_pitch: 0.0,
            look_mix: 0.0,
            target_look_mix: 0.0,
            blink_phase: 0.0,
            frame: MascotFrame::default(),
        }
    }
}

impl MascotEngine {
    /// Updates the target mascot pose (state + face expression) and resets blink phase on change.
    pub fn set_pose(&mut self, next: MascotPoseTarget) {
        if next != self.pose {
            self.pose = next;
            self.morph_t = 0.0;
            self.blink_phase = 0.0;
        }
    }

    /// Steers external pointer gaze tracking (`yaw`, `pitch` in `[-1, 1]`, `mix` in `[0, 1]`).
    pub fn set_look(&mut self, yaw: f32, pitch: f32, mix: f32) {
        self.target_yaw = if yaw.is_finite() {
            yaw.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        self.target_pitch = if pitch.is_finite() {
            pitch.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        self.target_look_mix = if mix.is_finite() {
            mix.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    /// Returns the total simulated time accumulated by the engine in seconds.
    #[must_use]
    pub const fn time_secs(&self) -> f32 {
        self.time_secs
    }

    /// Returns the current blink cycle phase in `[0.0, 4.6)` seconds.
    #[must_use]
    pub const fn blink_phase(&self) -> f32 {
        self.blink_phase
    }

    /// Advances the simulation by `dt_secs` (clamped to `[0.0, MAX_DT_SECS]`)
    /// and updates the reusable internal [`MascotFrame`] in place.
    pub fn step(&mut self, dt_secs: f32) -> &MascotFrame {
        let motion = self.integrate(dt_secs);
        self.frame.ensure_contour_len();
        write_contour_into(&mut self.frame.body_xy, motion, self.time_secs);
        self.frame.eyes = self.compute_eyes(motion.cx, motion.cy, self.time_secs);
        (self.frame.notif, self.frame.notch) =
            self.compute_notification_discs(motion.cx, motion.cy);
        &self.frame
    }

    /// Advances the simulation by `dt_secs` and writes directly into a caller-owned
    /// reusable [`MascotFrame`], eliminating per-frame `Vec` allocations when callers
    /// retain a scratch frame across animation ticks.
    pub fn step_into(&mut self, dt_secs: f32, out: &mut MascotFrame) {
        let motion = self.integrate(dt_secs);
        out.ensure_contour_len();
        write_contour_into(&mut out.body_xy, motion, self.time_secs);
        out.eyes = self.compute_eyes(motion.cx, motion.cy, self.time_secs);
        (out.notif, out.notch) = self.compute_notification_discs(motion.cx, motion.cy);
    }

    /// Advances the simulation by `dt_secs` and packs the entire frame into a flat
    /// `f32` slice for zero-copy WASM linear-memory transfer.
    ///
    /// Returns [`FLAT_FRAME_FLOATS`] on success, or `0` if `out.len() < FLAT_FRAME_FLOATS`
    /// (without mutating simulation state).
    pub fn step_into_slice(&mut self, dt_secs: f32, out: &mut [f32]) -> usize {
        const CONTOUR_LEN: usize = BODY_SAMPLES * 2;
        if out.len() < FLAT_FRAME_FLOATS {
            return 0;
        }
        let motion = self.integrate(dt_secs);
        write_contour_into(&mut out[..CONTOUR_LEN], motion, self.time_secs);
        let eyes = self.compute_eyes(motion.cx, motion.cy, self.time_secs);
        let (notif, notch) = self.compute_notification_discs(motion.cx, motion.cy);

        let mut offset = CONTOUR_LEN;
        for eye in &eyes {
            out[offset..offset + 6].copy_from_slice(&eye.matrix);
            out[offset + 6] = eye.width;
            out[offset + 7] = eye.height;
            out[offset + 8] = eye.alpha;
            offset += 9;
        }
        write_disc_slot(&mut out[offset..offset + 4], notif);
        write_disc_slot(&mut out[offset + 4..offset + 8], notch);
        FLAT_FRAME_FLOATS
    }

    fn integrate(&mut self, dt_secs: f32) -> BodyMotion {
        let dt = if dt_secs.is_finite() {
            dt_secs.clamp(0.0, MAX_DT_SECS)
        } else {
            0.0
        };
        self.time_secs += dt;
        if self.morph_t < 1.0 {
            self.morph_t = dt.mul_add(INV_FACE_MORPH_SECS, self.morph_t).min(1.0);
        }
        if self.look_yaw.to_bits() != self.target_yaw.to_bits()
            || self.look_pitch.to_bits() != self.target_pitch.to_bits()
            || self.look_mix.to_bits() != self.target_look_mix.to_bits()
        {
            let look_alpha = (dt * INV_LOOK_MORPH_SECS).min(1.0);
            self.look_yaw = lerp(self.look_yaw, self.target_yaw, look_alpha);
            self.look_pitch = lerp(self.look_pitch, self.target_pitch, look_alpha);
            self.look_mix = lerp(self.look_mix, self.target_look_mix, look_alpha);
        }
        let next_blink = self.blink_phase + dt;
        self.blink_phase = if next_blink >= BLINK_PERIOD_SECS {
            next_blink - BLINK_PERIOD_SECS
        } else {
            next_blink
        };

        let t = self.time_secs;
        match self.pose.state {
            MascotStateId::Idle => BodyMotion {
                cx: 0.0,
                cy: (t * 1.4).sin() * 0.8,
                sx: 1.0,
                sy: 1.0,
                wobble: 0.015,
            },
            MascotStateId::InklingSway => BodyMotion {
                cx: (t * 1.1).sin() * 1.6,
                cy: (t * 2.2).cos() * 0.6,
                sx: 1.0,
                sy: 1.0,
                wobble: 0.02,
            },
            MascotStateId::InklingDrift => {
                let s25 = (t * 2.5).sin() * 0.025;
                BodyMotion {
                    cx: (t * 1.25).sin() * 2.4,
                    cy: (t * 1.9).cos() * 1.8,
                    sx: 1.0 + s25,
                    sy: 1.0 - s25,
                    wobble: 0.04,
                }
            }
            MascotStateId::Notify => {
                let (s45, c45) = (t * 4.5).sin_cos();
                let scale_delta = c45 * 0.03;
                BodyMotion {
                    cx: 0.0,
                    cy: -s45.abs() * 2.5,
                    sx: 1.0 + scale_delta,
                    sy: 1.0 - scale_delta,
                    wobble: 0.03,
                }
            }
        }
    }

    #[must_use]
    fn compute_eyes(&self, cx: f32, cy: f32, t: f32) -> [EyeTransform; 2] {
        let blink = blink_scale(self.blink_phase);
        let (eye_w, eye_h) = match self.pose.face {
            MascotFace::Calm => (5.2, 7.6),
            MascotFace::Attentive => (5.6, 8.6),
            MascotFace::Curious => (6.0, 9.0),
            MascotFace::Sad => (5.4, 5.2),
        };
        let inv_mix = 1.0 - self.look_mix;
        let drift_x = if inv_mix > 0.0 {
            (t * 0.7).sin() * inv_mix * 2.0
        } else {
            0.0
        };
        let gaze_x = (self.look_yaw * self.look_mix).mul_add(9.5, drift_x);
        let gaze_y = self.look_pitch * self.look_mix * 6.5;

        let sep = 10.5;
        let height = (eye_h * blink).max(1.0);
        let alpha = (-gaze_x.abs())
            .mul_add(INV_GAZE_ALPHA_RANGE, 1.0)
            .clamp(0.4, 1.0);
        let is_sad = matches!(self.pose.face, MascotFace::Sad);
        let base_x = cx + gaze_x;
        let ey = cy + gaze_y - 2.0;
        let (cos_t, sin_abs) = if is_sad {
            (SAD_TILT_COS, SAD_TILT_SIN)
        } else {
            (1.0, 0.0)
        };
        [
            EyeTransform {
                matrix: [cos_t, -sin_abs, sin_abs, cos_t, base_x - sep, ey],
                width: eye_w,
                height,
                alpha,
            },
            EyeTransform {
                matrix: [cos_t, sin_abs, -sin_abs, cos_t, base_x + sep, ey],
                width: eye_w,
                height,
                alpha,
            },
        ]
    }

    #[must_use]
    fn compute_notification_discs(&self, cx: f32, cy: f32) -> (Option<Disc>, Option<Disc>) {
        if matches!(self.pose.state, MascotStateId::Notify) {
            let dot = Disc {
                x: cx + BASE_RADIUS * 0.76,
                y: cy - BASE_RADIUS * 0.76,
                r: 6.5,
            };
            let notch = Disc {
                x: dot.x,
                y: dot.y,
                r: dot.r + 3.2,
            };
            (Some(dot), Some(notch))
        } else {
            (None, None)
        }
    }

    #[must_use]
    pub fn current_frame(&self) -> &MascotFrame {
        &self.frame
    }
}

fn write_contour_into(buf: &mut [f32], motion: BodyMotion, t: f32) {
    let basis = &*CONTOUR_BASIS;
    let (sin_t3, cos_t3) = (t * 2.1).sin_cos();
    let (sin_t5, cos_t5) = (t * 1.7).sin_cos();
    let wobble_half = motion.wobble * 0.5;
    let horiz_radius = BASE_RADIUS * motion.sx;
    let vert_radius = BASE_RADIUS * motion.sy;

    let (pairs, _) = buf.as_chunks_mut::<2>();
    if motion.cx.to_bits() == 0
        && (motion.sx - 1.0).abs() <= f32::EPSILON
        && (motion.sy - 1.0).abs() <= f32::EPSILON
    {
        for (i, pair) in pairs.iter_mut().take(BODY_SAMPLES).enumerate() {
            let h3 = basis.sin_3a[i].mul_add(cos_t3, basis.cos_3a[i] * sin_t3);
            let h5 = basis.cos_5a[i].mul_add(cos_t5, basis.sin_5a[i] * sin_t5);
            let r = BASE_RADIUS * motion.wobble.mul_add(h3, wobble_half.mul_add(h5, 1.0));
            pair[0] = basis.cos_a[i] * r;
            pair[1] = basis.sin_a[i].mul_add(r, motion.cy);
        }
        return;
    }
    for (i, pair) in pairs.iter_mut().take(BODY_SAMPLES).enumerate() {
        let h3 = basis.sin_3a[i].mul_add(cos_t3, basis.cos_3a[i] * sin_t3);
        let h5 = basis.cos_5a[i].mul_add(cos_t5, basis.sin_5a[i] * sin_t5);
        let harmonic = motion.wobble.mul_add(h3, wobble_half.mul_add(h5, 1.0));
        pair[0] = (basis.cos_a[i] * horiz_radius).mul_add(harmonic, motion.cx);
        pair[1] = (basis.sin_a[i] * vert_radius).mul_add(harmonic, motion.cy);
    }
}

/// Branchless Hermite smoothstep interpolation over `[edge0, edge1]`.
#[must_use]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if !span.is_finite() || span.abs() <= f32::EPSILON {
        return f32::from(u8::from(x >= edge1));
    }
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (-2.0_f32).mul_add(t, 3.0)
}

/// Branchless blink eye-height multiplier in `[0.12, 1.0]` with no transcendental calls.
/// Uses a quartic bell approximation matching `sin(PI * p)` within `1e-3` on `[0, 1]`.
#[must_use]
pub fn blink_scale(blink_phase: f32) -> f32 {
    let p = ((blink_phase - BLINK_START_SECS) * INV_BLINK_WINDOW_SECS).clamp(0.0, 1.0);
    let para = 4.0 * p * (1.0 - p);
    let bell = para * 0.225_f32.mul_add(para, 0.775);
    (-0.88_f32).mul_add(bell, 1.0)
}

#[inline]
fn write_disc_slot(dst: &mut [f32], disc: Option<Disc>) {
    if let Some(d) = disc {
        dst[0] = 1.0;
        dst[1] = d.x;
        dst[2] = d.y;
        dst[3] = d.r;
    } else {
        dst.fill(0.0);
    }
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    (b - a).mul_add(t, a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_fast_path_and_precomputed_damping_match_general_integration() {
        assert!((SAD_TILT_COS - 0.18_f32.cos()).abs() < 1e-6);
        assert!((SAD_TILT_SIN - 0.18_f32.sin()).abs() < 1e-6);

        let mut engine = MascotEngine::default();
        engine.set_pose(MascotPoseTarget {
            state: MascotStateId::Idle,
            face: MascotFace::Sad,
        });
        for _ in 0..400 {
            {
                let frame = engine.step(0.025);
                assert!(frame.body_xy.iter().all(|v| v.is_finite()));
                assert!((frame.eyes[0].matrix[0] - SAD_TILT_COS).abs() < f32::EPSILON);
                assert!((frame.eyes[0].matrix[1] + SAD_TILT_SIN).abs() < f32::EPSILON);
                assert!((frame.eyes[1].matrix[1] - SAD_TILT_SIN).abs() < f32::EPSILON);
            }
            assert!(engine.blink_phase() >= 0.0 && engine.blink_phase() < BLINK_PERIOD_SECS);
        }

        // Verify exact idle contour coordinates at settled timestamp.
        let t = engine.time_secs();
        let cy = (t * 1.4).sin() * 0.8;
        let frame = engine.current_frame();
        for i in 0..BODY_SAMPLES {
            #[allow(clippy::cast_precision_loss)]
            let angle = (i as f32 / BODY_SAMPLES as f32) * TAU;
            let harmonic = 1.0
                + 0.015 * (angle * 3.0 + t * 2.1).sin()
                + 0.0075 * (angle * 5.0 - t * 1.7).cos();
            let r = BASE_RADIUS * harmonic;
            assert!((frame.body_xy[i * 2] - angle.cos() * r).abs() < 1e-4);
            assert!((frame.body_xy[i * 2 + 1] - (cy + angle.sin() * r)).abs() < 1e-4);
        }

        // Full look_mix == 1.0 converges cleanly without NaN.
        engine.set_look(0.5, -0.25, 1.0);
        for _ in 0..40 {
            let frame = engine.step(0.05);
            assert!(
                frame
                    .eyes
                    .iter()
                    .all(|e| e.matrix.iter().all(|v| v.is_finite()))
            );
        }
    }

    #[test]
    fn step_into_slice_matches_structured_frame_and_guards_short_slices() {
        let mut structured = MascotEngine::default();
        let mut flat_engine = MascotEngine::default();
        let mut short_buf = [0.0_f32; FLAT_FRAME_FLOATS - 1];
        assert_eq!(flat_engine.step_into_slice(0.016, &mut short_buf), 0);
        assert!(flat_engine.time_secs().abs() < f32::EPSILON);

        let mut buf = [0.0_f32; FLAT_FRAME_FLOATS];
        for pose in [
            MascotPoseTarget {
                state: MascotStateId::InklingDrift,
                face: MascotFace::Calm,
            },
            MascotPoseTarget {
                state: MascotStateId::Notify,
                face: MascotFace::Curious,
            },
            MascotPoseTarget {
                state: MascotStateId::Idle,
                face: MascotFace::Sad,
            },
        ] {
            structured.set_pose(pose);
            flat_engine.set_pose(pose);
            let frame = structured.step(0.02);
            let written = flat_engine.step_into_slice(0.02, &mut buf);
            assert_eq!(written, FLAT_FRAME_FLOATS);
            assert_eq!(&buf[..BODY_SAMPLES * 2], frame.body_xy.as_slice());

            let eye0_off = BODY_SAMPLES * 2;
            assert_eq!(&buf[eye0_off..eye0_off + 6], &frame.eyes[0].matrix);
            assert!((buf[eye0_off + 6] - frame.eyes[0].width).abs() < f32::EPSILON);
            assert!((buf[eye0_off + 7] - frame.eyes[0].height).abs() < f32::EPSILON);
            assert!((buf[eye0_off + 8] - frame.eyes[0].alpha).abs() < f32::EPSILON);

            let disc_off = BODY_SAMPLES * 2 + 18;
            if let Some(dot) = frame.notif {
                assert!((buf[disc_off] - 1.0).abs() < f32::EPSILON);
                assert!((buf[disc_off + 1] - dot.x).abs() < f32::EPSILON);
                assert!((buf[disc_off + 2] - dot.y).abs() < f32::EPSILON);
                assert!((buf[disc_off + 3] - dot.r).abs() < f32::EPSILON);
            } else {
                assert_eq!(&buf[disc_off..disc_off + 4], &[0.0; 4]);
            }
        }
    }

    #[test]
    fn smoothstep_and_blink_scale_match_expected_curves_branchlessly() {
        assert!((smoothstep(0.0, 1.0, -0.5) - 0.0).abs() < f32::EPSILON);
        assert!((smoothstep(0.0, 1.0, 0.0) - 0.0).abs() < f32::EPSILON);
        assert!((smoothstep(0.0, 1.0, 0.5) - 0.5).abs() < f32::EPSILON);
        assert!((smoothstep(0.0, 1.0, 1.0) - 1.0).abs() < f32::EPSILON);
        assert!((smoothstep(0.0, 1.0, 2.0) - 1.0).abs() < f32::EPSILON);
        assert!((smoothstep(1.0, 1.0, 0.5) - 0.0).abs() < f32::EPSILON);
        assert!((smoothstep(1.0, 1.0, 1.0) - 1.0).abs() < f32::EPSILON);

        // Outside blink window must be exactly 1.0.
        assert!((blink_scale(0.0) - 1.0).abs() < f32::EPSILON);
        assert!((blink_scale(4.44) - 1.0).abs() < f32::EPSILON);
        assert!((blink_scale(4.60) - 1.0).abs() < 1e-5);
        assert!((blink_scale(4.61) - 1.0).abs() < f32::EPSILON);
        // Peak blink at midpoint (4.52) must be 0.12.
        assert!((blink_scale(4.52) - 0.12).abs() < 1e-5);
        // Entire blink window matches reference sine bell within 1e-3.
        for step in 0..=32 {
            #[allow(clippy::cast_precision_loss)]
            let p = (step as f32) / 32.0;
            let phase = 4.44 + p * 0.16;
            let expected = 1.0 - (p * std::f32::consts::PI).sin() * 0.88;
            assert!((blink_scale(phase) - expected).abs() < 1e-3);
        }
    }

    #[test]
    fn precomputed_harmonic_basis_matches_direct_trig_evaluation() {
        let mut engine = MascotEngine::default();
        for _ in 0..25 {
            let _ = engine.step(0.032);
        }
        let t = engine.time_secs();
        let frame = engine.current_frame();

        let cx = (t * 1.25).sin() * 2.4;
        let cy = (t * 1.9).cos() * 1.8;
        let sx = 1.0 + (t * 2.5).sin() * 0.025;
        let sy = 1.0 - (t * 2.5).sin() * 0.025;
        let wobble = 0.04_f32;

        for i in 0..BODY_SAMPLES {
            #[allow(clippy::cast_precision_loss)]
            let angle = (i as f32 / BODY_SAMPLES as f32) * TAU;
            let harmonic = 1.0
                + wobble * (angle * 3.0 + t * 2.1).sin()
                + (wobble * 0.5) * (angle * 5.0 - t * 1.7).cos();
            let r = BASE_RADIUS * harmonic;
            let expected_x = cx + angle.cos() * r * sx;
            let expected_y = cy + angle.sin() * r * sy;
            assert!((frame.body_xy[i * 2] - expected_x).abs() < 1e-4);
            assert!((frame.body_xy[i * 2 + 1] - expected_y).abs() < 1e-4);
        }
    }

    #[test]
    fn step_into_reuses_contour_buffer_without_reallocation() {
        let mut direct = MascotEngine::default();
        let mut scratch_engine = MascotEngine::default();
        let mut scratch_frame = MascotFrame::default();
        let initial_ptr = scratch_frame.body_xy.as_ptr();
        let initial_cap = scratch_frame.body_xy.capacity();

        for _ in 0..100 {
            let expected = direct.step(0.016);
            scratch_engine.step_into(0.016, &mut scratch_frame);
            assert_eq!(scratch_frame.body_xy.as_ptr(), initial_ptr);
            assert_eq!(scratch_frame.body_xy.capacity(), initial_cap);
            assert_eq!(&scratch_frame, expected);
        }

        let mut copied = MascotFrame::default();
        let copy_ptr = copied.body_xy.as_ptr();
        copied.copy_from(&scratch_frame);
        assert_eq!(copied.body_xy.as_ptr(), copy_ptr);
        assert_eq!(copied, scratch_frame);
    }

    #[test]
    fn clamps_dt_spikes_and_non_finite_steps_safely() {
        let mut spiked = MascotEngine::default();
        let mut capped = MascotEngine::default();

        let spiked_frame = spiked.step(30.0).clone();
        let capped_frame = capped.step(MAX_DT_SECS).clone();

        assert!((spiked.time_secs() - MAX_DT_SECS).abs() < f32::EPSILON);
        assert_eq!(spiked_frame.body_xy, capped_frame.body_xy);
        assert!(spiked_frame.body_xy.iter().all(|v| v.is_finite()));

        let before = spiked.time_secs();
        let after_nan = spiked.step(f32::NAN).clone();
        let after_neg = spiked.step(-5.0).clone();
        assert!((spiked.time_secs() - before).abs() < f32::EPSILON);
        assert!(after_nan.body_xy.iter().all(|v| v.is_finite()));
        assert!(after_neg.body_xy.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn mood_transitions_reset_blink_phase_and_keep_contour_and_eyes_finite() {
        let mut engine = MascotEngine::default();
        // Advance into the blink window (4.44..4.60).
        for _ in 0..90 {
            let _ = engine.step(0.05);
        }
        assert!(engine.blink_phase() > 4.44);

        // Setting the identical pose keeps the current blink phase intact.
        let phase_before = engine.blink_phase();
        engine.set_pose(MascotPoseTarget {
            state: MascotStateId::InklingDrift,
            face: MascotFace::Calm,
        });
        assert!((engine.blink_phase() - phase_before).abs() < f32::EPSILON);

        let moods = [
            MascotPoseTarget {
                state: MascotStateId::Notify,
                face: MascotFace::Curious,
            },
            MascotPoseTarget {
                state: MascotStateId::Idle,
                face: MascotFace::Sad,
            },
            MascotPoseTarget {
                state: MascotStateId::InklingSway,
                face: MascotFace::Attentive,
            },
        ];

        for pose in moods {
            engine.set_pose(pose);
            assert!(engine.blink_phase().abs() < f32::EPSILON);
            let frame = engine.step(0.016).clone();
            assert!(frame.body_xy.iter().all(|v| v.is_finite()));
            for eye in &frame.eyes {
                assert!(eye.matrix.iter().all(|v| v.is_finite()));
                assert!(eye.width.is_finite() && eye.height.is_finite() && eye.height > 4.0);
                assert!(eye.alpha.is_finite());
            }
            if matches!(pose.state, MascotStateId::Notify) {
                let dot = frame.notif.expect("notify dot");
                assert!(dot.x.is_finite() && dot.y.is_finite() && dot.r.is_finite());
            } else {
                assert!(frame.notif.is_none());
            }
        }
    }
}
