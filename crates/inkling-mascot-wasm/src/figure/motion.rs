//! Kinematics, pose synthesis, blending, gaze sphere projection, and eye containment.

#![allow(clippy::cast_precision_loss, clippy::similar_names)]

use std::f64::consts::{PI, TAU};
use std::sync::LazyLock;

use super::tables::{pair, tables};
use super::types::{
    Body, EYE_H, EYE_SPLIT, EYE_W, ExpressionDef, EyeShape, FIGURE_R, FIGURE_SAMPLES, FigureLook,
    FigureStateId, Gaze, Notif, Pose, REST_GAZE,
};

/// Closest an eye may come to the outline on a steady face, in body radii.
const FACE_MARGIN: f64 = 0.11;
const BLINK_SECONDS: f64 = 0.18;

const NOTIF_ANGLE_DEG: f64 = -42.0;
const NOTIF_DIST: f64 = 1.003;
const NOTIF_R: f64 = 0.15;
const NOTIF_POP: f64 = 1.14;
const NOTIF_MARGIN: f64 = 0.054;

#[inline]
pub(super) fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

#[inline]
pub(super) fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[inline]
pub(super) fn ease_out(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(5)
}

struct NoiseChannel {
    freq: f64,
    seed: f64,
    s2: f64,
    c2: f64,
    s3: f64,
    c3: f64,
}

impl NoiseChannel {
    fn new(period: f64, seed: f64) -> Self {
        let (s2, c2) = (1.1 - 0.3 * seed).sin_cos();
        let (s3, c3) = (2.4 - 0.7 * seed).sin_cos();
        Self {
            freq: TAU / period,
            seed,
            s2,
            c2,
            s3,
            c3,
        }
    }

    #[inline]
    fn eval(&self, t: f64) -> f64 {
        let (s1, c1) = (t * self.freq + self.seed).sin_cos();
        let s1_sq = s1 * s1;
        let c1_sq = c1 * c1;
        let sin2 = 2.0 * s1 * c1;
        let cos2 = c1_sq - s1_sq;
        let sin3 = s1 * (3.0 - 4.0 * s1_sq);
        let cos3 = c1 * (4.0 * c1_sq - 3.0);
        0.55 * s1
            + 0.3 * (sin2 * self.c2 + cos2 * self.s2)
            + 0.15 * (sin3 * self.c3 + cos3 * self.s3)
    }
}

static REST_NOISE: LazyLock<[NoiseChannel; 7]> = LazyLock::new(|| {
    [
        NoiseChannel::new(11.3, 0.4),
        NoiseChannel::new(3.7, 2.1),
        NoiseChannel::new(9.1, 1.3),
        NoiseChannel::new(4.3, 0.7),
        NoiseChannel::new(13.7, 3.2),
        NoiseChannel::new(7.9, 1.9),
        NoiseChannel::new(5.3, 0.3),
    ]
});

const BREATH_FREQ: f64 = TAU / 3.4;

pub(super) fn radius_at(radii: &[f64; FIGURE_SAMPLES], angle: f64) -> f64 {
    let n = FIGURE_SAMPLES as f64;
    let t = ((((angle / TAU) % 1.0) + 1.0) % 1.0) * n;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let i = t.floor() as usize;
    lerp(
        radii[i % FIGURE_SAMPLES],
        radii[(i + 1) % FIGURE_SAMPLES],
        t - i as f64,
    )
}

pub(super) fn lid_at(t: f64) -> f64 {
    let blinks = &tables().blinks;
    let mut lo = 0_usize;
    let mut hi = blinks.len();
    while lo < hi {
        let mid = usize::midpoint(lo, hi);
        if blinks[mid] <= t {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if lo == 0 {
        return 1.0;
    }
    let k = (t - blinks[lo - 1]) / BLINK_SECONDS;
    if k > 1.0 {
        return 1.0;
    }
    if k < 0.45 {
        1.0 - k / 0.45
    } else {
        (k - 0.45) / 0.55
    }
}

#[inline]
pub(super) fn figure_blink_scale(lid: f64) -> f64 {
    0.06 + 0.94 * clamp(lid, 0.0, 1.0)
}

pub(super) struct RestLife {
    pub(super) d_yaw: f64,
    pub(super) d_pitch: f64,
    pub(super) d_roll: f64,
    pub(super) drift_x: f64,
    pub(super) drift_y: f64,
    pub(super) breath: f64,
}

pub(super) fn rest_life(t: f64, wander: f64) -> RestLife {
    let ch = &*REST_NOISE;
    let (d_yaw, d_pitch, d_roll) = if wander == 0.0 {
        (0.0, 0.0, 0.0)
    } else {
        (
            (ch[0].eval(t) * 5.5 + ch[1].eval(t) * 1.6) * wander,
            (ch[2].eval(t) * 4.2 + ch[3].eval(t) * 1.3) * wander,
            ch[4].eval(t) * 2.2 * wander,
        )
    };
    RestLife {
        d_yaw,
        d_pitch,
        d_roll,
        drift_x: ch[5].eval(t) * 0.006,
        drift_y: ch[6].eval(t) * 0.007,
        breath: 1.0 + (t * BREATH_FREQ).sin() * 0.005,
    }
}

#[inline]
fn spin(u: [f64; 3], v: [f64; 3], angle: f64) -> ([f64; 3], [f64; 3]) {
    let (s, c) = angle.sin_cos();
    (
        [
            u[0] * c + v[0] * s,
            u[1] * c + v[1] * s,
            u[2] * c + v[2] * s,
        ],
        [
            v[0] * c - u[0] * s,
            v[1] * c - u[1] * s,
            v[2] * c - u[2] * s,
        ],
    )
}

pub(super) struct EyePlace {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) a: f64,
    pub(super) b: f64,
    pub(super) c: f64,
    pub(super) d: f64,
    pub(super) depth: f64,
}

pub(super) fn eye_places(gaze: Gaze, scale: f64, split: f64) -> [EyePlace; 2] {
    let mut f = [0.0, 0.0, 1.0];
    let mut right = [1.0, 0.0, 0.0];
    let mut down = [0.0, 1.0, 0.0];
    (f, right) = spin(f, right, gaze.yaw.to_radians());
    (down, f) = spin(down, f, gaze.pitch.to_radians());
    (right, down) = spin(right, down, gaze.roll.to_radians());
    let place = |side: f64| -> EyePlace {
        let (ef, er) = spin(f, right, (split * side).to_radians());
        EyePlace {
            x: ef[0] * scale,
            y: ef[1] * scale,
            a: er[0],
            b: er[1],
            c: down[0],
            d: down[1],
            depth: ef[2],
        }
    };
    [place(-1.0), place(1.0)]
}

fn lerp_eye(a: EyeShape, b: EyeShape, t: f64) -> EyeShape {
    EyeShape {
        w: lerp(a.w, b.w, t),
        h: lerp(a.h, b.h, t),
        open: lerp(a.open, b.open, t),
        tilt: lerp(a.tilt, b.tilt, t),
    }
}

fn lerp_eyes(a: [EyeShape; 2], b: [EyeShape; 2], t: f64) -> [EyeShape; 2] {
    [lerp_eye(a[0], b[0], t), lerp_eye(a[1], b[1], t)]
}

fn lerp_gaze(a: Gaze, b: Gaze, t: f64) -> Gaze {
    Gaze {
        yaw: lerp(a.yaw, b.yaw, t),
        pitch: lerp(a.pitch, b.pitch, t),
        roll: lerp(a.roll, b.roll, t),
    }
}

pub(super) fn lerp_look(a: FigureLook, b: FigureLook, t: f64) -> FigureLook {
    FigureLook {
        yaw: lerp(a.yaw, b.yaw, t),
        pitch: lerp(a.pitch, b.pitch, t),
        mix: lerp(a.mix, b.mix, t),
        wander: lerp(a.wander, b.wander, t),
    }
}

pub(super) fn blend_expression(a: ExpressionDef, b: ExpressionDef, t: f64) -> ExpressionDef {
    ExpressionDef {
        id: b.id,
        gaze: lerp_gaze(a.gaze, b.gaze, t),
        split: lerp(a.split, b.split, t),
        eyes: lerp_eyes(a.eyes, b.eyes, t),
    }
}

fn blend_body(a: &Body, b: &Body, t: f64) -> Body {
    let mut radii = [0.0_f64; FIGURE_SAMPLES];
    for i in 0..FIGURE_SAMPLES {
        radii[i] = lerp(a.radii[i], b.radii[i], t);
    }
    let mut d_rot = b.rot - a.rot;
    while d_rot > PI {
        d_rot -= TAU;
    }
    while d_rot < -PI {
        d_rot += TAU;
    }
    Body {
        radii,
        rot: a.rot + d_rot * t,
        cx: lerp(a.cx, b.cx, t),
        cy: lerp(a.cy, b.cy, t),
        sx: lerp(a.sx, b.sx, t),
        sy: lerp(a.sy, b.sy, t),
    }
}

pub(super) fn blend_pose(a: &Pose, b: &Pose, t: f64) -> Pose {
    Pose {
        body: blend_body(&a.body, &b.body, t),
        gaze: lerp_gaze(a.gaze, b.gaze, t),
        split: lerp(a.split, b.split, t),
        eyes: lerp_eyes(a.eyes, b.eyes, t),
        notif: if t < 0.5 { a.notif } else { b.notif },
    }
}

fn default_body() -> Body {
    Body {
        radii: [1.0; FIGURE_SAMPLES],
        rot: 0.0,
        cx: 0.0,
        cy: 0.0,
        sx: 1.0,
        sy: 1.0,
    }
}

fn drift_pose(t: f64) -> Pose {
    let t_tau = t * TAU;
    let a5 = 0.033 + 0.019 * (t_tau / 14.0).sin();
    let a3 = 0.024 + 0.013 * (t_tau / 10.0 + 2.1).sin();
    let a2 = 0.018 + 0.0096 * (t_tau / 21.0 + 4.2).sin();
    let a7 = 0.0072 + 0.0036 * (t_tau / 6.0 + 1.3).sin();
    let (sp5, cp5) = (0.8 + t_tau / 26.0).sin_cos();
    let (sp3, cp3) = (2.0 - t_tau / 17.0).sin_cos();
    let (sp7, cp7) = (t_tau / 8.0).sin_cos();

    let a5c = a5 * cp5;
    let a5s = -a5 * sp5;
    let a3c = a3 * cp3;
    let a3s = -a3 * sp3;
    let a7c = a7 * cp7;
    let a7s = -a7 * sp7;

    let tbl = tables();
    let mut raw = [0.0_f64; FIGURE_SAMPLES];
    let mut peak = 0.0_f64;
    for i in 0..FIGURE_SAMPLES {
        let v = 1.0
            + a5c * tbl.cos5[i]
            + a5s * tbl.sin5[i]
            + a3c * tbl.cos3[i]
            + a3s * tbl.sin3[i]
            + a2 * tbl.cos2_p2[i]
            + a7c * tbl.cos7[i]
            + a7s * tbl.sin7[i];
        raw[i] = v;
        if v > peak {
            peak = v;
        }
    }
    let scale = 1.06 / peak;
    for slot in &mut raw {
        *slot *= scale;
    }
    let mut body = default_body();
    body.radii = raw;
    Pose {
        body,
        gaze: Gaze {
            yaw: 15.0,
            pitch: REST_GAZE.pitch,
            roll: REST_GAZE.roll,
        },
        split: 10.5,
        eyes: pair(EYE_W, EYE_H, 0.0, 1.0),
        notif: None,
    }
}

pub(super) fn state_pose(state: FigureStateId, t: f64) -> Pose {
    match state {
        FigureStateId::Idle => Pose {
            body: default_body(),
            gaze: REST_GAZE,
            split: EYE_SPLIT,
            eyes: pair(EYE_W, EYE_H, 0.0, 1.0),
            notif: None,
        },
        FigureStateId::Notify => {
            let p = clamp(t / 0.45, 0.0, 1.0);
            let pop = 1.0 + (NOTIF_POP - 1.0) * (p * PI).sin() * (1.0 - p * 0.35);
            let r = NOTIF_R * if p < 1.0 { pop } else { 1.0 };
            let a = NOTIF_ANGLE_DEG.to_radians();
            Pose {
                body: default_body(),
                gaze: Gaze {
                    yaw: -21.94,
                    pitch: -5.82,
                    roll: -12.2,
                },
                split: 18.89,
                eyes: pair(0.505, 0.498, 0.0, 1.0),
                notif: Some(Notif {
                    x: a.cos() * NOTIF_DIST,
                    y: a.sin() * NOTIF_DIST,
                    r,
                    notch: r + NOTIF_MARGIN,
                }),
            }
        }
        FigureStateId::InklingSway => {
            let mut body = default_body();
            body.rot = 0.1 * ((t * TAU) / 6.0).sin();
            body.sy = 1.0 + 0.015 * ((t * TAU) / 3.0).sin();
            Pose {
                body,
                gaze: REST_GAZE,
                split: EYE_SPLIT,
                eyes: pair(EYE_W, EYE_H, 0.0, 1.0),
                notif: None,
            }
        }
        FigureStateId::InklingDrift | FigureStateId::InklingDriftFaced => drift_pose(t),
    }
}

#[derive(Clone, Copy)]
pub(super) struct Placed {
    pub(super) w: f64,
    pub(super) h: f64,
    pub(super) ax: f64,
    pub(super) ay: f64,
    pub(super) cx: f64,
    pub(super) cy: f64,
    pub(super) k: f64,
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) alpha: f64,
}

impl Placed {
    pub(super) const ZERO: Self = Self {
        w: 0.0,
        h: 0.0,
        ax: 0.0,
        ay: 0.0,
        cx: 0.0,
        cy: 0.0,
        k: 0.0,
        x: 0.0,
        y: 0.0,
        alpha: 0.0,
    };
}

/// Precomputed `(sin, cos, sign_sin, sign_cos)` samples around the 16-point eye perimeter ring.
static KEEP_INSIDE_RING: LazyLock<[(f64, f64, f64, f64); 16]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let a = (i as f64 / 16.0) * TAU;
        let (sa, ca) = a.sin_cos();
        let sign_ca = if ca > 0.0 {
            1.0
        } else if ca < 0.0 {
            -1.0
        } else {
            0.0
        };
        let sign_sa = if sa > 0.0 {
            1.0
        } else if sa < 0.0 {
            -1.0
        } else {
            0.0
        };
        (sa, ca, sign_sa, sign_ca)
    })
});

pub(super) fn keep_inside(eyes: &mut [Placed], body: &Body, cx: f64, cy: f64) {
    let squash_r = body.sx.min(body.sy) * FIGURE_R;
    let margin_r = FACE_MARGIN * FIGURE_R;
    let ring = &*KEEP_INSIDE_RING;
    for _ in 0..3 {
        let mut push_x = 0.0_f64;
        let mut push_y = 0.0_f64;
        for eye in eyes.iter() {
            let hw = eye.w * 0.5;
            let hh = eye.h * 0.5;
            let r = hw.min(hh);
            let hwr = hw - r;
            let hhr = hh - r;
            let mut overflow = 0.0_f64;
            for &(sa, ca, sign_sa, sign_ca) in ring {
                let px = sign_ca * hwr + r * ca;
                let py = sign_sa * hhr + r * sa;
                let qx = eye.x + eye.ax * px + eye.cx * py - cx;
                let qy = eye.y + (eye.ay * px + eye.cy * py) * eye.k - cy;
                let edge = radius_at(&body.radii, qy.atan2(qx) - body.rot) * squash_r;
                let dist = qx.hypot(qy) + margin_r - edge;
                if dist > overflow {
                    overflow = dist;
                }
            }
            let dx = eye.x - cx;
            let dy = eye.y - cy;
            let len = dx.hypot(dy);
            if overflow <= 0.0 || len < 1e-6 {
                continue;
            }
            push_x -= (overflow * dx) / len;
            push_y -= (overflow * dy) / len;
        }
        if push_x == 0.0 && push_y == 0.0 {
            return;
        }
        for eye in eyes.iter_mut() {
            eye.x += push_x;
            eye.y += push_y;
        }
    }
}
