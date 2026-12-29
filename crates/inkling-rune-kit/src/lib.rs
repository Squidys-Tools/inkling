//! Inkling's warm editorial design system for Anomaly Rune.
//!
//! Combines Inkling's four contrast-verified palettes, custom SVG icon catalog,
//! native GPU Blot vector mascot, liquid-goo progress bar, and reusable editorial components.

#![forbid(unsafe_code)]

pub mod blot;
pub mod components;
pub mod goo;
pub mod icons;
pub mod palette;

pub use blot::{BlotTone, blot_eyes_el, blot_figure_el, blot_shape, blot_static_el};
pub use components::{
    card_shell, empty_state, hairline, icon_for_kind, kbd_pill, kind_badge, kind_eyebrow,
    kind_label, section_eyebrow, sized, space_dot, space_tile, status_chip,
};
pub use goo::{goo_progress_el, goo_progress_pixels};
pub use palette::{
    InklingBookPalette, InklingCardPalette, InklingItemPalette, InklingKindPalette,
    InklingMascotPalette, InklingSpacePalette, InklingThemeMode, InklingTokens, kit, tokens_for,
};
