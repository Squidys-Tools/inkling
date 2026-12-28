//! Four contrast-verified Inkling palettes (Dark, Light, Dark High-Contrast, Light High-Contrast)
//! attached to `rune_kit::Kit` via `KitExt`.

mod dark;
mod kit;
mod light;

use inkling_protocol::{ItemKind, SpaceColor};
use rune::Color;
use rune_kit::{Kit, KitExt};

pub use kit::kit;

/// Active visual theme mode for Inkling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum InklingThemeMode {
    /// Warm charcoal dark palette (`#0a0a09` app canvas, `#e5ddd2` bone ink, `#b0714f` copper accent).
    #[default]
    Dark,
    /// Warm paper light palette (`#efebe5` app canvas, `#23201c` ink, `#985130` copper accent).
    Light,
    /// High-contrast dark palette (AAA text, 3:1 edges and focus rings).
    DarkHighContrast,
    /// High-contrast light palette (AAA text, 3:1 edges and focus rings).
    LightHighContrast,
}

impl InklingThemeMode {
    /// All four supported theme modes in UI order.
    pub const ALL: [Self; 4] = [
        Self::Dark,
        Self::Light,
        Self::DarkHighContrast,
        Self::LightHighContrast,
    ];

    /// Whether this mode uses a dark surface polarity.
    #[must_use]
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark | Self::DarkHighContrast)
    }

    /// Whether this mode enforces high-contrast borders and AAA text contrast.
    #[must_use]
    pub const fn is_high_contrast(self) -> bool {
        matches!(self, Self::DarkHighContrast | Self::LightHighContrast)
    }

    /// Human-readable label shown in Appearance settings and menus.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
            Self::DarkHighContrast => "Dark (High Contrast)",
            Self::LightHighContrast => "Light (High Contrast)",
        }
    }

    /// Switches dark/light polarity while preserving the high-contrast flag.
    #[must_use]
    pub const fn with_dark(self, dark: bool) -> Self {
        match (dark, self.is_high_contrast()) {
            (true, false) => Self::Dark,
            (false, false) => Self::Light,
            (true, true) => Self::DarkHighContrast,
            (false, true) => Self::LightHighContrast,
        }
    }

    /// Switches high-contrast while preserving the dark/light polarity.
    #[must_use]
    pub const fn with_high_contrast(self, high_contrast: bool) -> Self {
        match (self.is_dark(), high_contrast) {
            (true, false) => Self::Dark,
            (false, false) => Self::Light,
            (true, true) => Self::DarkHighContrast,
            (false, true) => Self::LightHighContrast,
        }
    }
}

/// Space accent hues across Inkling's six named Space colors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InklingSpacePalette {
    pub orange: Color,
    pub green: Color,
    pub blue: Color,
    pub pink: Color,
    pub purple: Color,
    pub yellow: Color,
}

impl InklingSpacePalette {
    /// Resolves a protocol [`SpaceColor`] to its theme-tuned [`Color`].
    #[must_use]
    pub const fn for_space(self, color: SpaceColor) -> Color {
        match color {
            SpaceColor::Orange => self.orange,
            SpaceColor::Green => self.green,
            SpaceColor::Blue => self.blue,
            SpaceColor::Pink => self.pink,
            SpaceColor::Purple => self.purple,
            SpaceColor::Yellow => self.yellow,
        }
    }
}

/// Editorial hue per item kind for cards, filters, and storage breakdown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InklingKindPalette {
    pub article: Color,
    pub image: Color,
    pub note: Color,
    pub pdf: Color,
    pub quote: Color,
    pub video: Color,
    pub post: Color,
    pub book: Color,
    pub file: Color,
}

impl InklingKindPalette {
    /// Resolves a protocol [`ItemKind`] to its theme-tuned accent [`Color`].
    #[must_use]
    pub const fn for_kind(self, kind: ItemKind) -> Color {
        match kind {
            ItemKind::Article => self.article,
            ItemKind::Image => self.image,
            ItemKind::Note => self.note,
            ItemKind::Pdf => self.pdf,
            ItemKind::Quote => self.quote,
            ItemKind::Video => self.video,
            ItemKind::Post => self.post,
            ItemKind::Book => self.book,
            ItemKind::File => self.file,
        }
    }
}

/// Editorial card surfaces, rims, quote parchment, and paper stack roles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InklingCardPalette {
    pub words: Color,
    pub words_edge: Color,
    pub paper: Color,
    pub paper_edge: Color,
    pub paper_back: Color,
    pub article_muted: Color,
    pub article_line: Color,
    pub stamp_edge: Color,
    pub stamp_ink: Color,
    pub quote_kicker: Color,
    pub quote_mark: Color,
    pub quote_text: Color,
    pub quote_rule: Color,
    pub clip_ground: Color,
    pub meta_scrim: Color,
    pub post_paper: Color,
    pub post_rule: Color,
    pub edge: Color,
    pub tile_button: Color,
    pub drop_wash: Color,
}

/// Drawn cloth book artwork tones.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InklingBookPalette {
    pub cloth_rust: Color,
    pub cloth_teal: Color,
    pub cloth_navy: Color,
    pub cloth_olive: Color,
    pub cloth_plum: Color,
    pub foil: Color,
    pub page: Color,
    pub page_line: Color,
}

/// Item stage, editorial reader, and note-writing roles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InklingItemPalette {
    pub stage: Color,
    pub stage_dot: Color,
    pub pdf_paper: Color,
    pub accent_glow: Color,
    pub accent_tint: Color,
    pub writing_ink: Color,
    pub code_ink: Color,
    pub link_ink: Color,
    pub link_rule: Color,
    pub quote_rule: Color,
    pub quote_ink: Color,
}

/// Concrete colors for Blot mascot rendering.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InklingMascotPalette {
    pub body: Color,
    pub eye_cutout: Color,
    pub notification: Color,
}

/// Full Inkling semantic token extension attached to `rune_kit::Kit`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InklingTokens {
    pub mode: InklingThemeMode,
    pub window: Color,
    pub app: Color,
    pub frame: Color,
    pub sunken: Color,
    pub surface: Color,
    pub raised: Color,
    pub hover: Color,
    pub border: Color,
    pub border_strong: Color,
    pub ink: Color,
    pub ink_strong: Color,
    pub ink_soft: Color,
    pub muted: Color,
    pub faint: Color,
    pub accent: Color,
    pub accent_strong: Color,
    pub accent_soft: Color,
    pub focus_ring: Color,
    pub selection: Color,
    pub on_accent: Color,
    pub danger: Color,
    pub danger_soft: Color,
    pub success: Color,
    pub success_strong: Color,
    pub success_soft: Color,
    pub glass: Color,
    pub glass_thin: Color,
    pub glass_edge: Color,
    pub scrim: Color,
    pub modal_scrim: Color,
    pub space: InklingSpacePalette,
    pub kind: InklingKindPalette,
    pub card: InklingCardPalette,
    pub book: InklingBookPalette,
    pub item: InklingItemPalette,
    pub mascot: InklingMascotPalette,
}

impl KitExt for InklingTokens {
    fn derive(kit: &Kit) -> Self {
        let mode = if kit.dark {
            InklingThemeMode::Dark
        } else {
            InklingThemeMode::Light
        };
        tokens_for(mode)
    }
}

#[must_use]
pub(super) fn c(hex: &str) -> Color {
    rune::hex(hex).unwrap_or(Color::BLACK)
}

#[must_use]
pub(super) fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    let base = rune::hex(&format!("#{r:02x}{g:02x}{b:02x}")).unwrap_or(Color::BLACK);
    Color { a, ..base }
}

#[must_use]
pub(super) fn default_book_palette() -> InklingBookPalette {
    InklingBookPalette {
        cloth_rust: c("#5b2f2a"),
        cloth_teal: c("#1f4a4a"),
        cloth_navy: c("#26304a"),
        cloth_olive: c("#45452a"),
        cloth_plum: c("#44283d"),
        foil: c("#e6c48c"),
        page: c("#efe7d7"),
        page_line: c("#d0c6b3"),
    }
}

/// Builds the full [`InklingTokens`] for `mode`.
#[must_use]
pub fn tokens_for(mode: InklingThemeMode) -> InklingTokens {
    match mode {
        InklingThemeMode::Dark => dark::dark_tokens(),
        InklingThemeMode::DarkHighContrast => dark::dark_high_contrast_tokens(),
        InklingThemeMode::Light => light::light_tokens(),
        InklingThemeMode::LightHighContrast => light::light_high_contrast_tokens(),
    }
}
