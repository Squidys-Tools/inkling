//! Four contrast-verified Inkling palettes (Dark, Light, Dark High-Contrast, Light High-Contrast)
//! attached to `rune_kit::Kit` via `KitExt`.

mod dark;
mod kit;
mod light;
mod tokens;

pub use kit::kit;
pub use tokens::{
    InklingBookPalette, InklingCardPalette, InklingItemPalette, InklingKindPalette,
    InklingMascotPalette, InklingSpacePalette, InklingThemeMode, InklingTokens, tokens_for,
};

use tokens::{c, default_book_palette, rgba};
