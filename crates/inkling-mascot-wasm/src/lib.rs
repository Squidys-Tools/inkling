//! Allocation-free Rust/WASM mascot physics & animation engine for off-main-thread
//! `OffscreenCanvas` rendering.

pub mod engine;
mod ffi;
pub mod figure;
pub mod frame;
pub mod mood;

pub use engine::{MascotEngine, blink_scale, smoothstep};
pub use frame::{BASE_RADIUS, BODY_SAMPLES, Disc, EyeTransform, FLAT_FRAME_FLOATS, MascotFrame};
pub use mood::{
    MascotFace, MascotMood, MascotPoseTarget, MascotSignals, MascotStateId, SearchFocus, mood_for,
    pose_for,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mood_and_pose_rules_match_product_contract() {
        let sad = mood_for(MascotSignals {
            busy: true,
            search: SearchFocus::FocusedTyping,
            capture_failed: true,
        });
        assert_eq!(sad.face, MascotFace::Sad);
        assert_eq!(pose_for(sad, false).state, MascotStateId::Idle);

        let busy = mood_for(MascotSignals {
            busy: true,
            ..Default::default()
        });
        assert_eq!(pose_for(busy, false).state, MascotStateId::Notify);

        let reduced = mood_for(MascotSignals {
            search: SearchFocus::FocusedTyping,
            ..Default::default()
        });
        assert_eq!(reduced.face, MascotFace::Curious);
        assert_eq!(pose_for(reduced, true).state, MascotStateId::InklingSway);
    }

    #[test]
    fn engine_steps_smoothly_and_emits_notification_dot_when_busy() {
        let mut engine = MascotEngine::default();
        let drift = engine.step(0.016);
        assert_eq!(drift.body_xy.len(), BODY_SAMPLES * 2);
        assert!(drift.notif.is_none());

        engine.set_pose(pose_for(
            mood_for(MascotSignals {
                busy: true,
                ..Default::default()
            }),
            false,
        ));
        let notify = engine.step(0.016);
        assert!(notify.notif.is_some());
        assert!(notify.notch.is_some());
    }
}
