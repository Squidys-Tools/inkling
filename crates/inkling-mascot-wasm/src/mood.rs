use serde::{Deserialize, Serialize};

/// High-level mascot face expression derived from UI state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MascotFace {
    #[default]
    Calm,
    Attentive,
    Curious,
    Sad,
}

impl MascotFace {
    #[must_use]
    pub const fn expression_id(self) -> &'static str {
        match self {
            Self::Calm => "neutre",
            Self::Attentive => "attentif",
            Self::Curious => "curieux",
            Self::Sad => "triste",
        }
    }
}

/// Active animation state matching Inkling's mascot state machine.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MascotStateId {
    Idle,
    Notify,
    InklingSway,
    #[default]
    InklingDrift,
}

/// Search bar focus & typing state (making unfocused-typing unrepresentable).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SearchFocus {
    #[default]
    Unfocused,
    FocusedEmpty,
    FocusedTyping,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MascotMood {
    pub busy: bool,
    pub face: MascotFace,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MascotSignals {
    pub busy: bool,
    pub search: SearchFocus,
    pub capture_failed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MascotPoseTarget {
    pub state: MascotStateId,
    pub face: MascotFace,
}

/// Computes the mascot mood from live UI signals (100% parity with `mascot/mood.ts`).
#[must_use]
pub const fn mood_for(signals: MascotSignals) -> MascotMood {
    let face = if signals.capture_failed {
        MascotFace::Sad
    } else {
        match signals.search {
            SearchFocus::Unfocused => MascotFace::Calm,
            SearchFocus::FocusedEmpty => MascotFace::Attentive,
            SearchFocus::FocusedTyping => MascotFace::Curious,
        }
    };
    MascotMood {
        busy: signals.busy,
        face,
    }
}

/// Maps mood + reduced-motion preference to target mascot state & expression.
#[must_use]
pub const fn pose_for(mood: MascotMood, reduced_motion: bool) -> MascotPoseTarget {
    let state = if matches!(mood.face, MascotFace::Sad) {
        MascotStateId::Idle
    } else if mood.busy {
        MascotStateId::Notify
    } else if reduced_motion {
        MascotStateId::InklingSway
    } else {
        MascotStateId::InklingDrift
    };
    MascotPoseTarget {
        state,
        face: mood.face,
    }
}
