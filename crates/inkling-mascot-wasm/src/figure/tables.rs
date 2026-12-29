#![allow(clippy::cast_precision_loss, clippy::too_many_lines)]

use std::f64::consts::TAU;
use std::sync::OnceLock;

use super::{
    EYE_H, EYE_SPLIT, EYE_W, ExpressionDef, EyeShape, FIGURE_SAMPLES, FigureExpressionId,
    FigureStateId, Gaze, REST_GAZE,
};

pub(super) const fn eye(w: f64, h: f64, tilt: f64, open: f64) -> EyeShape {
    EyeShape { w, h, open, tilt }
}

pub(super) const fn pair(w: f64, h: f64, tilt: f64, open: f64) -> [EyeShape; 2] {
    [eye(w, h, tilt, open), eye(w, h, -tilt, open)]
}

pub(super) const fn expression_def(id: FigureExpressionId) -> ExpressionDef {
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

pub(super) const fn face_offset_for(
    state: FigureStateId,
    expr: Option<FigureExpressionId>,
) -> (f64, f64) {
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

pub(super) struct Tables {
    pub(super) cos: [f64; FIGURE_SAMPLES],
    pub(super) sin: [f64; FIGURE_SAMPLES],
    pub(super) cos5: [f64; FIGURE_SAMPLES],
    pub(super) sin5: [f64; FIGURE_SAMPLES],
    pub(super) cos3: [f64; FIGURE_SAMPLES],
    pub(super) sin3: [f64; FIGURE_SAMPLES],
    pub(super) cos2_p2: [f64; FIGURE_SAMPLES],
    pub(super) cos7: [f64; FIGURE_SAMPLES],
    pub(super) sin7: [f64; FIGURE_SAMPLES],
    pub(super) splash: [f64; FIGURE_SAMPLES],
    pub(super) blinks: Vec<f64>,
}

pub(super) fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut cos = [0.0_f64; FIGURE_SAMPLES];
        let mut sin = [0.0_f64; FIGURE_SAMPLES];
        let mut cos5 = [0.0_f64; FIGURE_SAMPLES];
        let mut sin5 = [0.0_f64; FIGURE_SAMPLES];
        let mut cos3 = [0.0_f64; FIGURE_SAMPLES];
        let mut sin3 = [0.0_f64; FIGURE_SAMPLES];
        let mut cos2_p2 = [0.0_f64; FIGURE_SAMPLES];
        let mut cos7 = [0.0_f64; FIGURE_SAMPLES];
        let mut sin7 = [0.0_f64; FIGURE_SAMPLES];
        let mut raw = [0.0_f64; FIGURE_SAMPLES];
        let mut peak = 0.0_f64;
        for i in 0..FIGURE_SAMPLES {
            let a = (i as f64 / FIGURE_SAMPLES as f64) * TAU;
            (sin[i], cos[i]) = a.sin_cos();
            (sin5[i], cos5[i]) = (5.0 * a).sin_cos();
            (sin3[i], cos3[i]) = (3.0 * a).sin_cos();
            cos2_p2[i] = (2.0 * a + 2.0).cos();
            (sin7[i], cos7[i]) = (7.0 * a).sin_cos();
            let v = 1.0 + 0.09 * (5.0 * a + 0.8).cos() + 0.05 * cos2_p2[i];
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
            cos5,
            sin5,
            cos3,
            sin3,
            cos2_p2,
            cos7,
            sin7,
            splash,
            blinks,
        }
    })
}
