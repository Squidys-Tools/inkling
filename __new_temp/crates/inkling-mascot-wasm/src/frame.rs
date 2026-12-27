use serde::{Deserialize, Serialize};

/// Contour sample resolution (smooth closed curve around the mascot blob).
pub const BODY_SAMPLES: usize = 64;
/// Base resting body radius in figure coordinates.
pub const BASE_RADIUS: f32 = 34.0;
/// Face transition duration in seconds.
pub const FACE_MORPH_SECS: f32 = 0.45;
/// Pointer-tracking gaze transition duration in seconds.
pub const LOOK_MORPH_SECS: f32 = 0.24;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Disc {
    pub x: f32,
    pub y: f32,
    pub r: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct EyeTransform {
    /// 2D affine canvas matrix `[a, b, c, d, e, f]`.
    pub matrix: [f32; 6],
    pub width: f32,
    pub height: f32,
    pub alpha: f32,
}

/// Reusable zero-allocation frame buffer written by the mascot physics engine
/// and consumed by an `OffscreenCanvas` Web Worker.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MascotFrame {
    /// Interleaved `[x0, y0, x1, y1, ...]` contour coordinates (`BODY_SAMPLES * 2` floats).
    pub body_xy: Vec<f32>,
    pub eyes: [EyeTransform; 2],
    pub notif: Option<Disc>,
    pub notch: Option<Disc>,
}

impl Default for MascotFrame {
    fn default() -> Self {
        Self {
            body_xy: vec![0.0; BODY_SAMPLES * 2],
            eyes: [EyeTransform::default(); 2],
            notif: None,
            notch: None,
        }
    }
}
