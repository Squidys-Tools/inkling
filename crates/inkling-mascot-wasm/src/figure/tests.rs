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
