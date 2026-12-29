//! The blot's mood, and when it moves: for a few seconds after something happens to it and
//! while background jobs run. Otherwise it rests, and nothing is drawn.

use std::time::Duration;

use inkling_mascot_wasm::figure::{FigureEngine, FigureExpressionId, FigureStateId};

use super::InklingApp;

/// How long the blot moves after it is shown or its mood changes.
const AWAKE_SECS: f64 = 4.0;
const FRAME: Duration = Duration::from_millis(33);
/// A late frame, such as after the computer slept, moves the blot no further than this.
const MAX_STEP_SECS: f64 = 0.064;
/// Longer than any change of face, so a still blot shows the new one and not its start.
const SETTLED_SECS: f64 = 1.0;

#[derive(Debug)]
pub(super) struct BlotMotion {
    mood: (FigureStateId, FigureExpressionId),
    /// Something happened since the last frame.
    stirred: bool,
    awake_until: f64,
    last_frame: Option<f64>,
}

impl Default for BlotMotion {
    fn default() -> Self {
        Self {
            mood: (FigureStateId::InklingDriftFaced, FigureExpressionId::Neutre),
            stirred: true,
            awake_until: 0.0,
            last_frame: None,
        }
    }
}

impl InklingApp {
    /// Gives the blot the face that fits what the app is doing.
    pub fn sync_mascot_mood(&mut self) {
        let mood = if self.library.error_banner.is_some() {
            (FigureStateId::Idle, FigureExpressionId::Triste)
        } else if self.library.active_jobs > 0 {
            (FigureStateId::Notify, FigureExpressionId::Attentif)
        } else if self.search_focused || !self.search.text.is_empty() {
            (
                FigureStateId::InklingDriftFaced,
                FigureExpressionId::Curieux,
            )
        } else {
            (FigureStateId::InklingDriftFaced, FigureExpressionId::Neutre)
        };
        let at = if self.blot.still() {
            self.clock_secs - SETTLED_SECS
        } else {
            self.clock_secs
        };
        self.mascot.set_state(mood.0, at);
        self.mascot.set_expression(Some(mood.1), at);
        if mood != self.blot_motion.mood {
            self.blot_motion.mood = mood;
            self.blot_motion.stirred = true;
        }
    }

    /// Moves the blot on to `now`, in seconds since the window opened. Returns how long to
    /// wait for its next frame, or `None` once it is resting.
    pub fn animate_blot(&mut self, now: f64) -> Option<Duration> {
        let motion = &mut self.blot_motion;
        if std::mem::take(&mut motion.stirred) {
            motion.awake_until = now + AWAKE_SECS;
        }
        let awake = now < motion.awake_until
            || self.library.active_jobs > 0
            || (motion.last_frame.is_some() && FigureEngine::mid_blink(self.clock_secs));
        if !awake || self.blot.still() {
            motion.last_frame = None;
            // A face that changed while still is drawn once.
            self.blot.advance(&self.mascot, self.clock_secs);
            return None;
        }
        let step = motion
            .last_frame
            .map_or(0.0, |last| (now - last).clamp(0.0, MAX_STEP_SECS));
        motion.last_frame = Some(now);
        self.clock_secs += step;
        self.blot.advance(&self.mascot, self.clock_secs);
        Some(FRAME)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs frames 33 ms apart from `from` until the blot rests, and says when that was.
    fn run_until_rest(app: &mut InklingApp, from: f64) -> Option<f64> {
        (0..1_000)
            .map(|frame| from + f64::from(frame) * 0.033)
            .find(|now| app.animate_blot(*now).is_none())
    }

    #[test]
    fn it_moves_after_a_change_and_then_rests() {
        let mut app = InklingApp::new_empty();
        let started = app.clock_secs;
        let rested = run_until_rest(&mut app, 0.0).expect("rests");
        assert!((4.0..4.5).contains(&rested), "{rested}");
        assert!(app.clock_secs > started + 3.0);
        assert!(!FigureEngine::mid_blink(app.clock_secs));

        app.search_focused = true;
        app.sync_mascot_mood();
        assert!(app.animate_blot(100.0).is_some());
    }

    #[test]
    fn it_keeps_moving_while_jobs_run() {
        let mut app = InklingApp::new_empty();
        app.library.active_jobs = 1;
        app.sync_mascot_mood();
        assert_eq!(run_until_rest(&mut app, 0.0), None);
        app.library.active_jobs = 0;
        app.sync_mascot_mood();
        assert!(run_until_rest(&mut app, 40.0).is_some());
    }

    #[test]
    fn it_stays_still_when_less_motion_is_asked_for() {
        let mut app = InklingApp::new_empty();
        app.blot.set_still(true);
        app.library.active_jobs = 1;
        app.sync_mascot_mood();
        let at = app.clock_secs;
        assert_eq!(app.animate_blot(0.0), None);
        assert!((app.clock_secs - at).abs() < f64::EPSILON);
    }
}
