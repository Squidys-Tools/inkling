//! Stable-only per-version changelog entries rendered at `/changelog` and `/changelog/<version>`.

/// Classification tag for a changelog item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    New,
    Fixed,
    Faster,
}

impl ChangeKind {
    /// Display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::New => "New",
            Self::Fixed => "Fixed",
            Self::Faster => "Faster",
        }
    }
}

/// One change bullet inside a stable release.
#[derive(Debug, Clone, Copy)]
pub struct ChangeItem {
    pub kind: ChangeKind,
    pub text: &'static str,
}

/// One stable Inkling release with its own dedicated page at `/changelog/<version>`.
#[derive(Debug, Clone, Copy)]
pub struct StableRelease {
    pub version: &'static str,
    pub summary: &'static str,
    pub items: &'static [ChangeItem],
}

/// Stable releases shown in reverse chronological order.
pub const STABLE_RELEASES: &[StableRelease] = &[StableRelease {
    version: "0.2.0",
    summary: "Rebuilt Inkling from the ground up.",
    items: &[ChangeItem {
        kind: ChangeKind::New,
        text: "Rebuilt Inkling from the ground up.",
    }],
}];
