//! Exact `f64` Rust/WASM port of Inkling's Blot `FigureEngine`, split into
//! types, motion/kinematics, static lookup tables, engine sampler, and tests.

mod engine;
mod motion;
mod tables;
mod types;

#[cfg(test)]
mod tests;

pub use engine::FigureEngine;
pub use types::{
    FIGURE_FACE_MORPH, FIGURE_FRAME_FLOATS, FIGURE_LOOK_MORPH, FIGURE_R, FIGURE_SAMPLES,
    FigureExpressionId, FigureLook, FigureStateId,
};

use types::{EYE_H, EYE_SPLIT, EYE_W, ExpressionDef, EyeShape, Gaze, REST_GAZE};
