//! Crisp inline SVG vector icon library for Inkling web pages (zero Unicode arrow fallbacks).

use maud::{Markup, PreEscaped};

/// Right arrow SVG (`16×16`).
#[must_use]
pub const fn arrow_right() -> PreEscaped<&'static str> {
    PreEscaped(
        r#"<svg class="ink-icon" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M3.5 8h9m0 0-3.5-3.5M12.5 8 9 11.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
    )
}

/// External link north-east arrow SVG (`14×14`).
#[must_use]
pub const fn external() -> PreEscaped<&'static str> {
    PreEscaped(
        r#"<svg class="ink-icon" width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M5 11 11 5m0 0H6.5M11 5v4.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
    )
}

/// Checkmark SVG (`16×16`).
#[must_use]
pub const fn check() -> PreEscaped<&'static str> {
    PreEscaped(
        r#"<svg class="ink-icon" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M3.5 8.5 6.5 11.5 12.5 4.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
    )
}

/// Download tray arrow SVG (`16×16`).
#[must_use]
pub const fn download() -> PreEscaped<&'static str> {
    PreEscaped(
        r#"<svg class="ink-icon" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M8 2.5v7.5m0 0 3-3m-3 3-3-3M3 13h10" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>"#,
    )
}

/// Shield SVG (`18×18`).
#[must_use]
pub const fn shield() -> PreEscaped<&'static str> {
    PreEscaped(
        r#"<svg class="ink-icon" width="18" height="18" viewBox="0 0 20 20" fill="none" aria-hidden="true"><path d="M10 2.5 16.5 5v4.7c0 3.9-2.7 6.8-6.5 7.8-3.8-1-6.5-3.9-6.5-7.8V5L10 2.5Z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/></svg>"#,
    )
}

/// Search magnifier SVG (`16×16`).
#[must_use]
pub const fn search() -> PreEscaped<&'static str> {
    PreEscaped(
        r#"<svg class="ink-icon" width="16" height="16" viewBox="0 0 16 16" fill="none" aria-hidden="true"><circle cx="7" cy="7" r="4.5" stroke="currentColor" stroke-width="1.5"/><path d="m10.5 10.5 3 3" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/></svg>"#,
    )
}

/// Inkling Blot mascot silhouette SVG mark (`size × size`).
#[must_use]
pub fn blot_mark(size: u16) -> Markup {
    PreEscaped(format!(
        r#"<svg class="ink-blot-mark" width="{size}" height="{size}" viewBox="0 0 64 64" fill="none" aria-hidden="true"><path d="M32 6C19.2 6 10 15.8 10 29.4c0 12.6 7.4 23.6 18.8 26.8 6.8 1.9 14.7 0.2 19.6-4.8 4.4-4.5 6.6-11.1 6.2-18.8C54 18.2 44.8 6 32 6Z" fill="currentColor"/><circle cx="24.5" cy="27.5" r="3.4" fill="var(--ink-surface)"/><circle cx="38.5" cy="27.5" r="3.4" fill="var(--ink-surface)"/></svg>"#
    ))
}
