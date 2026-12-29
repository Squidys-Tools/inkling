use serde::{Deserialize, Serialize};

/// Contour sample resolution (smooth closed curve around the mascot blob).
pub const BODY_SAMPLES: usize = 64;
/// Number of `f32` values written by [`crate::MascotEngine::step_into_slice`].
///
/// Layout: `BODY_SAMPLES * 2` contour coordinates, `2 * 9` eye fields
/// (`matrix[6], width, height, alpha`), `4` notification disc floats (`present, x, y, r`),
/// and `4` notch disc floats (`present, x, y, r`).
pub const FLAT_FRAME_FLOATS: usize = BODY_SAMPLES * 2 + 2 * 9 + 8;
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

/// Reusable zero-allocation frame buffer written by the mascot physics engine.
///
/// Consumed by an `OffscreenCanvas` Web Worker or native renderer without per-frame allocation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

impl MascotFrame {
    /// Ensures `body_xy` holds exactly `BODY_SAMPLES * 2` floats, reusing existing capacity.
    pub fn ensure_contour_len(&mut self) {
        const TARGET_LEN: usize = BODY_SAMPLES * 2;
        if self.body_xy.len() != TARGET_LEN {
            self.body_xy.resize(TARGET_LEN, 0.0);
        }
    }

    /// Copies all frame fields from `src` into `self` without reallocating `body_xy`.
    pub fn copy_from(&mut self, src: &Self) {
        self.body_xy.resize(src.body_xy.len(), 0.0);
        self.body_xy.copy_from_slice(&src.body_xy);
        self.eyes = src.eyes;
        self.notif = src.notif;
        self.notch = src.notch;
    }
}
