//! Core Blot mascot figure constants, states, expressions, and pose structures.

/// Points around the outline; every body is one radius per angle.
pub const FIGURE_SAMPLES: usize = 64;
/// Resting body radius in figure coordinates.
pub const FIGURE_R: f64 = 100.0;
/// Face transition duration in seconds.
pub const FIGURE_FACE_MORPH: f64 = 0.45;
/// Pointer-tracking gaze transition duration in seconds.
pub const FIGURE_LOOK_MORPH: f64 = 0.24;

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
    pub(super) const fn morph(self) -> f64 {
        match self {
            Self::Idle => 0.45,
            Self::Notify => 0.5,
            Self::InklingSway => 0.6,
            Self::InklingDrift | Self::InklingDriftFaced => 0.8,
        }
    }

    #[must_use]
    pub(super) const fn blink_in(self) -> bool {
        matches!(self, Self::Notify)
    }

    #[must_use]
    pub(super) const fn rest_body(self) -> bool {
        matches!(self, Self::Idle | Self::Notify | Self::InklingSway)
    }

    #[must_use]
    pub(super) const fn takes_face(self) -> bool {
        matches!(
            self,
            Self::Idle | Self::InklingSway | Self::InklingDriftFaced
        )
    }

    #[must_use]
    pub(super) const fn steady_face(self) -> bool {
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
pub(super) struct Gaze {
    pub(super) yaw: f64,
    pub(super) pitch: f64,
    pub(super) roll: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct EyeShape {
    pub(super) w: f64,
    pub(super) h: f64,
    pub(super) open: f64,
    pub(super) tilt: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ExpressionDef {
    pub(super) id: FigureExpressionId,
    pub(super) gaze: Gaze,
    pub(super) split: f64,
    pub(super) eyes: [EyeShape; 2],
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Body {
    pub(super) radii: [f64; FIGURE_SAMPLES],
    pub(super) rot: f64,
    pub(super) cx: f64,
    pub(super) cy: f64,
    pub(super) sx: f64,
    pub(super) sy: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Notif {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) r: f64,
    pub(super) notch: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Pose {
    pub(super) body: Body,
    pub(super) gaze: Gaze,
    pub(super) split: f64,
    pub(super) eyes: [EyeShape; 2],
    pub(super) notif: Option<Notif>,
}

/// External pointer gaze tracking state.
#[derive(Debug, Clone, Copy)]
pub struct FigureLook {
    pub yaw: f64,
    pub pitch: f64,
    pub mix: f64,
    pub wander: f64,
}

pub(super) const NO_LOOK: FigureLook = FigureLook {
    yaw: 0.0,
    pitch: 0.0,
    mix: 0.0,
    wander: 1.0,
};

pub(super) const REST_GAZE: Gaze = Gaze {
    yaw: 28.49,
    pitch: 28.62,
    roll: -13.0,
};
pub(super) const EYE_SPLIT: f64 = 15.46;
pub(super) const EYE_W: f64 = 0.223;
pub(super) const EYE_H: f64 = 0.494;
