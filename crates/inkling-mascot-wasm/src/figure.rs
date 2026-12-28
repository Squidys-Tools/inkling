//! Exact `f64` Rust/WASM port of Inkling's Blot `FigureEngine` (`bloub` eye model,
//! 64-sample splash/drift body contours, 16 expressions, deterministic blink calendar,
//! gaze sphere projection, steady-face containment, and notification dot/notch).

#![allow(
    clippy::cast_precision_loss,
    clippy::too_many_lines,
    clippy::similar_names
)]
use std::f64::consts::{PI, TAU};
use std::sync::OnceLock;

/// Points around the outline; every body is one radius per angle.
pub const FIGURE_SAMPLES: usize = 64;
/// Resting body radius in figure coordinates.
pub const FIGURE_R: f64 = 100.0;
/// Face transition duration in seconds.
pub const FIGURE_FACE_MORPH: f64 = 0.45;
/// Pointer-tracking gaze transition duration in seconds.
pub const FIGURE_LOOK_MORPH: f64 = 0.24;
/// Closest an eye may come to the outline on a steady face, in body radii.
const FACE_MARGIN: f64 = 0.11;
const BLINK_SECONDS: f64 = 0.18;

const NOTIF_ANGLE_DEG: f64 = -42.0;
const NOTIF_DIST: f64 = 1.003;
const NOTIF_R: f64 = 0.15;
const NOTIF_POP: f64 = 1.14;
const NOTIF_MARGIN: f64 = 0.054;

/// Flat `f64` frame buffer length exported across the WASM ABI:
/// - `[0..128]`: 64 body `(x, y)` coordinates
/// - `[128]`: eye count (`0.0`, `1.0`, or `2.0`)
/// - `[129..155]`: up to 2 eyes, 13 floats each: `m[0..6], w, h, alpha, left, top, right, bottom`
/// - `[155..159]`: `notif_present, x, y, r`
/// - `[159..163]`: `notch_present, x, y, r`
pub const FIGURE_FRAME_FLOATS: usize = FIGURE_SAMPLES * 2 + 1 + 2 * 13 + 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum FigureStateId {
    Idle = 0,
    Notify = 1,
    InklingSway = 2,
    InklingDrift = 3,
    InklingDriftFaced = 4,
}

impl FigureStateId {
    #[must_use]
    pub const fn from_u32(v: u32) -> Self {
        match v {
            0 => Self::Idle,
            1 => Self::Notify,
            2 => Self::InklingSway,
            4 => Self::InklingDriftFaced,
            _ => Self::InklingDrift,
        }
    }

    #[must_use]
    const fn morph(self) -> f64 {
        match self {
            Self::Idle => 0.45,
            Self::Notify => 0.5,
            Self::InklingSway => 0.6,
            Self::InklingDrift | Self::InklingDriftFaced => 0.8,
        }
    }

    #[must_use]
    const fn blink_in(self) -> bool {
        matches!(self, Self::Notify)
    }

    #[must_use]
    const fn rest_body(self) -> bool {
        matches!(self, Self::Idle | Self::Notify | Self::InklingSway)
    }

    #[must_use]
    const fn takes_face(self) -> bool {
        matches!(
            self,
            Self::Idle | Self::InklingSway | Self::InklingDriftFaced
        )
    }

    #[must_use]
    const fn steady_face(self) -> bool {
        matches!(self, Self::InklingDrift | Self::InklingDriftFaced)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum FigureExpressionId {
    Neutre = 0,
    Attentif = 1,
    Surpris = 2,
    Excite = 3,
    Heureux = 4,
    Hilare = 5,
    Colere = 6,
    Triste = 7,
    Effraye = 8,
    Mefiant = 9,
    Confus = 10,
    Curieux = 11,
    Fier = 12,
    Timide = 13,
    Blase = 14,
    Somnolent = 15,
}

impl FigureExpressionId {
    #[must_use]
    pub const fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::Neutre),
            1 => Some(Self::Attentif),
            2 => Some(Self::Surpris),
            3 => Some(Self::Excite),
            4 => Some(Self::Heureux),
            5 => Some(Self::Hilare),
            6 => Some(Self::Colere),
            7 => Some(Self::Triste),
            8 => Some(Self::Effraye),
            9 => Some(Self::Mefiant),
            10 => Some(Self::Confus),
            11 => Some(Self::Curieux),
            12 => Some(Self::Fier),
            13 => Some(Self::Timide),
            14 => Some(Self::Blase),
            15 => Some(Self::Somnolent),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Gaze {
    yaw: f64,
    pitch: f64,
    roll: f64,
}

#[derive(Debug, Clone, Copy)]
struct EyeShape {
    w: f64,
    h: f64,
    open: f64,
    tilt: f64,
}

#[derive(Debug, Clone, Copy)]
struct ExpressionDef {
    id: FigureExpressionId,
    gaze: Gaze,
    split: f64,
    eyes: [EyeShape; 2],
}

#[derive(Debug, Clone, Copy)]
struct Body {
    radii: [f64; FIGURE_SAMPLES],
    rot: f64,
    cx: f64,
    cy: f64,
    sx: f64,
    sy: f64,
}

#[derive(Debug, Clone, Copy)]
struct Notif {
    x: f64,
    y: f64,
    r: f64,
    notch: f64,
}

#[derive(Debug, Clone, Copy)]
struct Pose {
    body: Body,
    gaze: Gaze,
    split: f64,
    eyes: [EyeShape; 2],
    notif: Option<Notif>,
}

/// External pointer gaze tracking state.
#[derive(Debug, Clone, Copy)]
pub struct FigureLook {
    pub yaw: f64,
    pub pitch: f64,
    pub mix: f64,
    pub wander: f64,
}

const NO_LOOK: FigureLook = FigureLook {
    yaw: 0.0,
    pitch: 0.0,
    mix: 0.0,
    wander: 1.0,
};

const REST_GAZE: Gaze = Gaze {
    yaw: 28.49,
    pitch: 28.62,
    roll: -13.0,
};
const EYE_SPLIT: f64 = 15.46;
const EYE_W: f64 = 0.223;
const EYE_H: f64 = 0.494;

const fn eye(w: f64, h: f64, tilt: f64, open: f64) -> EyeShape {
    EyeShape { w, h, open, tilt }
}

const fn pair(w: f64, h: f64, tilt: f64, open: f64) -> [EyeShape; 2] {
    [eye(w, h, tilt, open), eye(w, h, -tilt, open)]
}

const fn expression_def(id: FigureExpressionId) -> ExpressionDef {
    match id {
        FigureExpressionId::Neutre => ExpressionDef {
            id,
            gaze: REST_GAZE,
            split: EYE_SPLIT,
            eyes: [eye(EYE_W, EYE_H, 0.0, 1.0), eye(EYE_W, EYE_H, 0.0, 1.0)],
        },
        FigureExpressionId::Attentif => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: 4.0,
                pitch: 5.0,
                roll: -4.0,
            },
            split: 16.0,
            eyes: pair(0.21, 0.44, 0.0, 1.0),
        },
        FigureExpressionId::Surpris => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: 3.0,
                pitch: -3.0,
                roll: 0.0,
            },
            split: 19.0,
            eyes: pair(0.45, 0.47, 0.0, 1.0),
        },
        FigureExpressionId::Excite => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: 6.0,
                pitch: -14.0,
                roll: 0.0,
            },
            split: 19.5,
            eyes: pair(0.4, 0.56, -10.0, 1.0),
        },
        FigureExpressionId::Heureux => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: 5.0,
                pitch: 9.0,
                roll: 0.0,
            },
            split: 17.0,
            eyes: pair(0.27, 0.17, 14.0, 1.0),
        },
        FigureExpressionId::Hilare => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: 4.0,
                pitch: 14.0,
                roll: 0.0,
            },
            split: 18.0,
            eyes: pair(0.34, 0.13, 20.0, 1.0),
        },
        FigureExpressionId::Colere => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: 3.0,
                pitch: 7.0,
                roll: 0.0,
            },
            split: 17.0,
            eyes: pair(0.34, 0.15, 30.0, 1.0),
        },
        FigureExpressionId::Triste => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: 3.0,
                pitch: -13.0,
                roll: 0.0,
            },
            split: 16.0,
            eyes: pair(0.22, 0.4, -28.0, 1.0),
        },
        FigureExpressionId::Effraye => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: 2.0,
                pitch: -20.0,
                roll: 0.0,
            },
            split: 20.5,
            eyes: pair(0.4, 0.6, 0.0, 1.0),
        },
        FigureExpressionId::Mefiant => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: 12.0,
                pitch: 6.0,
                roll: -6.0,
            },
            split: 16.0,
            eyes: [eye(0.21, 0.4, 0.0, 1.0), eye(0.22, 0.15, 0.0, 1.0)],
        },
        FigureExpressionId::Confus => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: -14.0,
                pitch: 3.0,
                roll: 8.0,
            },
            split: 16.5,
            eyes: [eye(0.2, 0.44, -18.0, 1.0), eye(0.28, 0.17, 14.0, 1.0)],
        },
        FigureExpressionId::Curieux => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: 16.0,
                pitch: -9.0,
                roll: -15.0,
            },
            split: 16.5,
            eyes: [eye(0.24, 0.46, -8.0, 1.0), eye(0.2, 0.38, -8.0, 1.0)],
        },
        FigureExpressionId::Fier => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: 5.0,
                pitch: 17.0,
                roll: 0.0,
            },
            split: 17.0,
            eyes: pair(0.3, 0.15, 18.0, 1.0),
        },
        FigureExpressionId::Timide => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: -19.0,
                pitch: -14.0,
                roll: -7.0,
            },
            split: 14.0,
            eyes: pair(0.17, 0.3, 0.0, 1.0),
        },
        FigureExpressionId::Blase => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: -22.0,
                pitch: 2.0,
                roll: 0.0,
            },
            split: 16.0,
            eyes: pair(0.3, 0.12, 0.0, 1.0),
        },
        FigureExpressionId::Somnolent => ExpressionDef {
            id,
            gaze: Gaze {
                yaw: 6.0,
                pitch: -9.0,
                roll: -3.0,
            },
            split: 16.0,
            eyes: pair(0.2, 0.42, 0.0, 0.42),
        },
    }
}

const fn face_offset_for(state: FigureStateId, expr: Option<FigureExpressionId>) -> (f64, f64) {
    if !state.rest_body() {
        return (0.0, 0.0);
    }
    if matches!(state, FigureStateId::Notify) {
        return (0.290_524, -0.167_734);
    }
    match expr {
        None | Some(FigureExpressionId::Neutre) => (-0.065_492, 0.113_436),
        Some(FigureExpressionId::Excite) => (0.0, -0.231_519),
        Some(FigureExpressionId::Hilare) => (0.0, 0.105),
        Some(FigureExpressionId::Effraye) => (0.0, -0.313_883),
        Some(FigureExpressionId::Mefiant) => (-0.181_865, 0.105),
        Some(FigureExpressionId::Confus) => (0.229_815, 0.0),
        Some(FigureExpressionId::Curieux) => (-0.092_353, -0.053_32),
        Some(FigureExpressionId::Fier) => (-0.052_5, 0.090_933),
        Some(FigureExpressionId::Timide) => (0.192_291, -0.333_058),
        Some(FigureExpressionId::Blase) => (0.299_686, 0.0),
        Some(
            FigureExpressionId::Attentif
            | FigureExpressionId::Surpris
            | FigureExpressionId::Heureux
            | FigureExpressionId::Colere
            | FigureExpressionId::Triste
            | FigureExpressionId::Somnolent,
        ) => (0.0, 0.0),
    }
}

struct Tables {
    cos: [f64; FIGURE_SAMPLES],
    sin: [f64; FIGURE_SAMPLES],
    splash: [f64; FIGURE_SAMPLES],
    blinks: Vec<f64>,
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut cos = [0.0_f64; FIGURE_SAMPLES];
        let mut sin = [0.0_f64; FIGURE_SAMPLES];
        let mut raw = [0.0_f64; FIGURE_SAMPLES];
        let mut peak = 0.0_f64;
        for i in 0..FIGURE_SAMPLES {
            let a = (i as f64 / FIGURE_SAMPLES as f64) * TAU;
            cos[i] = a.cos();
            sin[i] = a.sin();
            let v = 1.0 + 0.09 * (5.0 * a + 0.8).cos() + 0.05 * (2.0 * a + 2.0).cos();
            raw[i] = v;
            if v > peak {
                peak = v;
            }
        }
        let mut splash = [0.0_f64; FIGURE_SAMPLES];
        let k = 1.06 / peak;
        for i in 0..FIGURE_SAMPLES {
            splash[i] = raw[i] * k;
        }

        // Exact mulberry32 blink calendar matching apps/renderer/src/mascot/figure/model.ts.
        let mut seed: u32 = 0x5eed;
        let mut next_random = || -> f64 {
            seed = seed.wrapping_add(0x6d2b_79f5);
            let mut t = (seed ^ (seed >> 15)).wrapping_mul(1 | seed);
            t = (t.wrapping_add((t ^ (t >> 7)).wrapping_mul(0x3d | t))) ^ t;
            f64::from(t ^ (t >> 14)) / 4_294_967_296.0
        };
        let mut blinks = Vec::with_capacity(320);
        let mut t = 1.4_f64;
        while t < 900.0 {
            blinks.push(t);
            t += 1.9 + next_random() * 2.7;
            if next_random() < 0.18 {
                blinks.push(t);
                t += 0.24;
            }
        }
        Tables {
            cos,
            sin,
            splash,
            blinks,
        }
    })
}

#[inline]
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

#[inline]
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[inline]
fn ease_out(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(5)
}

#[inline]
fn loop_noise(t: f64, period: f64, seed: f64) -> f64 {
    let p = (t / period) * TAU;
    0.55 * (p + seed).sin()
        + 0.3 * (2.0 * p + seed * 1.7 + 1.1).sin()
        + 0.15 * (3.0 * p + seed * 2.3 + 2.4).sin()
}

fn radius_at(radii: &[f64; FIGURE_SAMPLES], angle: f64) -> f64 {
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

fn lid_at(t: f64) -> f64 {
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
fn figure_blink_scale(lid: f64) -> f64 {
    0.06 + 0.94 * clamp(lid, 0.0, 1.0)
}

struct RestLife {
    d_yaw: f64,
    d_pitch: f64,
    d_roll: f64,
    drift_x: f64,
    drift_y: f64,
    breath: f64,
}

fn rest_life(t: f64, wander: f64) -> RestLife {
    RestLife {
        d_yaw: (loop_noise(t, 11.3, 0.4) * 5.5 + loop_noise(t, 3.7, 2.1) * 1.6) * wander,
        d_pitch: (loop_noise(t, 9.1, 1.3) * 4.2 + loop_noise(t, 4.3, 0.7) * 1.3) * wander,
        d_roll: loop_noise(t, 13.7, 3.2) * 2.2 * wander,
        drift_x: loop_noise(t, 7.9, 1.9) * 0.006,
        drift_y: loop_noise(t, 5.3, 0.3) * 0.007,
        breath: 1.0 + ((t / 3.4) * TAU).sin() * 0.005,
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

struct EyePlace {
    x: f64,
    y: f64,
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    depth: f64,
}

fn eye_places(gaze: Gaze, scale: f64, split: f64) -> [EyePlace; 2] {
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

fn lerp_look(a: FigureLook, b: FigureLook, t: f64) -> FigureLook {
    FigureLook {
        yaw: lerp(a.yaw, b.yaw, t),
        pitch: lerp(a.pitch, b.pitch, t),
        mix: lerp(a.mix, b.mix, t),
        wander: lerp(a.wander, b.wander, t),
    }
}

fn blend_expression(a: ExpressionDef, b: ExpressionDef, t: f64) -> ExpressionDef {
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

fn blend_pose(a: &Pose, b: &Pose, t: f64) -> Pose {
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
    let wave = |base: f64, depth: f64, period: f64, phase: f64| -> f64 {
        base + depth * ((t * TAU) / period + phase).sin()
    };
    let a5 = wave(0.033, 0.019, 14.0, 0.0);
    let a3 = wave(0.024, 0.013, 10.0, 2.1);
    let a2 = wave(0.018, 0.0096, 21.0, 4.2);
    let a7 = wave(0.0072, 0.0036, 6.0, 1.3);
    let p5 = 0.8 + (t * TAU) / 26.0;
    let p3 = 2.0 - (t * TAU) / 17.0;
    let p2 = 2.0;
    let p7 = (t * TAU) / 8.0;

    let mut raw = [0.0_f64; FIGURE_SAMPLES];
    let mut peak = 0.0_f64;
    for (i, slot) in raw.iter_mut().enumerate() {
        let a = (i as f64 / FIGURE_SAMPLES as f64) * TAU;
        let v = 1.0
            + a5 * (5.0 * a + p5).cos()
            + a3 * (3.0 * a + p3).cos()
            + a2 * (2.0 * a + p2).cos()
            + a7 * (7.0 * a + p7).cos();
        *slot = v;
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

fn state_pose(state: FigureStateId, t: f64) -> Pose {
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

struct Placed {
    w: f64,
    h: f64,
    ax: f64,
    ay: f64,
    cx: f64,
    cy: f64,
    k: f64,
    x: f64,
    y: f64,
    alpha: f64,
}

fn keep_inside(eyes: &mut [Placed], body: &Body, cx: f64, cy: f64) {
    let squash = body.sx.min(body.sy);
    for _ in 0..3 {
        let mut push_x = 0.0_f64;
        let mut push_y = 0.0_f64;
        for eye in eyes.iter() {
            let hw = eye.w / 2.0;
            let hh = eye.h / 2.0;
            let r = hw.min(hh);
            let mut overflow = 0.0_f64;
            for i in 0..16 {
                let a = (f64::from(i) / 16.0) * TAU;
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
                let px = sign_ca * (hw - r) + r * ca;
                let py = sign_sa * (hh - r) + r * sa;
                let qx = eye.x + eye.ax * px + eye.cx * py - cx;
                let qy = eye.y + (eye.ay * px + eye.cy * py) * eye.k - cy;
                let edge = radius_at(&body.radii, qy.atan2(qx) - body.rot) * squash * FIGURE_R;
                let dist = qx.hypot(qy) + FACE_MARGIN * FIGURE_R - edge;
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

        let mut placed: Vec<Placed> = Vec::with_capacity(2);
        let places = eye_places(gaze, FIGURE_R, pose.split);
        for (i, e) in places.iter().enumerate() {
            if e.depth <= 0.02 {
                continue;
            }
            let shape = pose.eyes[i];
            let (sp, cp) = shape.tilt.to_radians().sin_cos();
            let fit = reach(e.x, e.y);
            placed.push(Placed {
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
            });
        }
        if self.cur.steady_face() {
            keep_inside(
                &mut placed,
                b,
                (b.cx + life.drift_x) * FIGURE_R,
                (b.cy + life.drift_y) * FIGURE_R,
            );
        }

        let eye_base = FIGURE_SAMPLES * 2;
        out[eye_base] = placed.len() as f64;
        for idx in 0..2 {
            let slot = eye_base + 1 + idx * 13;
            if let Some(p) = placed.get(idx) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_all_states_and_emits_valid_finite_frames() {
        let mut buf = [0.0_f64; FIGURE_FRAME_FLOATS];
        for state in [
            FigureStateId::Idle,
            FigureStateId::Notify,
            FigureStateId::InklingSway,
            FigureStateId::InklingDrift,
            FigureStateId::InklingDriftFaced,
        ] {
            let mut engine = FigureEngine::new(state, Some(FigureExpressionId::Curieux));
            let written = engine.sample_into_slice(0.5, &mut buf);
            assert_eq!(written, FIGURE_FRAME_FLOATS);
            assert!(buf.iter().all(|v| v.is_finite()));
            assert!(buf[FIGURE_SAMPLES * 2] >= 1.0);
            if matches!(state, FigureStateId::Notify) {
                assert!((buf[FIGURE_SAMPLES * 2 + 1 + 26] - 1.0).abs() < f64::EPSILON);
            }
            engine.set_look(
                Some(FigureLook {
                    yaw: 12.0,
                    pitch: -8.0,
                    mix: 0.7,
                    wander: 0.5,
                }),
                0.5,
            );
            assert_eq!(engine.sample_into_slice(0.7, &mut buf), FIGURE_FRAME_FLOATS);
        }
    }
}
