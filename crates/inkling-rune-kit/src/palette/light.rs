//! Warm paper Light and AAA Light High-Contrast palettes for Inkling.

use super::{
    InklingCardPalette, InklingItemPalette, InklingKindPalette, InklingMascotPalette,
    InklingSpacePalette, InklingThemeMode, InklingTokens, c, default_book_palette, rgba,
};

#[must_use]
pub(super) fn light_tokens() -> InklingTokens {
    InklingTokens {
        mode: InklingThemeMode::Light,
        window: c("#e9e4dc"),
        app: c("#efebe5"),
        frame: c("#f6f3ee"),
        sunken: c("#eeeae3"),
        surface: c("#faf7f2"),
        raised: c("#ffffff"),
        hover: c("#dfd9cf"),
        border: c("#e0dad1"),
        border_strong: c("#c9c0b3"),
        ink: c("#23201c"),
        ink_strong: c("#14110e"),
        ink_soft: c("#3d3832"),
        muted: c("#665f56"),
        faint: c("#6b645b"),
        accent: c("#985130"),
        accent_strong: c("#843f20"),
        accent_soft: c("#f3e6dc"),
        focus_ring: c("#a9673f"),
        selection: c("#efd6c4"),
        on_accent: c("#fffaf5"),
        danger: c("#ad4329"),
        danger_soft: rgba(173, 67, 41, 0.1),
        success: c("#3d6f56"),
        success_strong: c("#2d5a43"),
        success_soft: rgba(61, 111, 86, 0.12),
        glass: rgba(251, 249, 245, 0.82),
        glass_thin: rgba(252, 250, 247, 0.88),
        glass_edge: rgba(48, 36, 24, 0.12),
        scrim: rgba(38, 30, 22, 0.3),
        modal_scrim: rgba(46, 38, 30, 0.42),
        space: InklingSpacePalette {
            orange: c("#a35a35"),
            green: c("#4f7b66"),
            blue: c("#5a6aa0"),
            pink: c("#ad5f5f"),
            purple: c("#8a619d"),
            yellow: c("#9a7a2e"),
        },
        kind: InklingKindPalette {
            article: c("#a35a35"),
            image: c("#5a6aa0"),
            note: c("#4c8582"),
            pdf: c("#ad5f5f"),
            quote: c("#9a7a2e"),
            video: c("#8a619d"),
            post: c("#4f7b66"),
            book: c("#8f6141"),
            file: c("#7a7369"),
        },
        card: InklingCardPalette {
            words: c("#fbfaf7"),
            words_edge: rgba(26, 23, 20, 0.1),
            paper: c("#fdfbf7"),
            paper_edge: rgba(60, 42, 24, 0.12),
            paper_back: c("#efe9e0"),
            article_muted: c("#6f675d"),
            article_line: c("#d8d1c6"),
            stamp_edge: c("#c99a7c"),
            stamp_ink: c("#8a4527"),
            quote_kicker: c("#7d7151"),
            quote_mark: c("#b29a55"),
            quote_text: c("#6b5a22"),
            quote_rule: c("#cdbb84"),
            clip_ground: c("#0d0c0b"),
            meta_scrim: rgba(0, 0, 0, 0.72),
            post_paper: c("#ffffff"),
            post_rule: rgba(15, 20, 25, 0.12),
            edge: rgba(60, 42, 24, 0.14),
            tile_button: rgba(255, 253, 250, 0.88),
            drop_wash: rgba(152, 81, 48, 0.1),
        },
        book: default_book_palette(),
        item: InklingItemPalette {
            stage: c("#ede8e0"),
            stage_dot: c("#e0dad0"),
            pdf_paper: c("#ffffff"),
            accent_glow: rgba(152, 81, 48, 0.12),
            accent_tint: rgba(152, 81, 48, 0.06),
            writing_ink: c("#26221d"),
            code_ink: c("#3b5a36"),
            link_ink: c("#8f4c2b"),
            link_rule: c("#dbb59c"),
            quote_rule: c("#b97a56"),
            quote_ink: c("#5c5348"),
        },
        mascot: InklingMascotPalette {
            body: c("#2b2623"),
            eye_cutout: c("#efebe5"),
            notification: c("#3b93f0"),
        },
    }
}

#[must_use]
pub(super) fn light_high_contrast_tokens() -> InklingTokens {
    let mut t = light_tokens();
    t.mode = InklingThemeMode::LightHighContrast;
    t.app = c("#f4f1ec");
    t.frame = c("#fffefc");
    t.sunken = c("#f2efe9");
    t.surface = c("#ffffff");
    t.hover = c("#d6cec1");
    t.border = c("#756d62");
    t.border_strong = c("#5e574e");
    t.ink = c("#0f0d0b");
    t.ink_strong = c("#000000");
    t.ink_soft = c("#26221e");
    t.muted = c("#48423b");
    t.faint = c("#5e574e");
    t.accent = c("#82401d");
    t.accent_strong = c("#6b3214");
    t.accent_soft = c("#f3e3d6");
    t.focus_ring = c("#82401d");
    t.selection = c("#e9c8b1");
    t.on_accent = c("#ffffff");
    t.danger = c("#9a3018");
    t.danger_soft = rgba(154, 48, 24, 0.12);
    t.success = c("#2b5a43");
    t.success_strong = c("#1d4532");
    t.success_soft = rgba(43, 90, 67, 0.14);
    t.glass = rgba(255, 255, 255, 0.95);
    t.glass_thin = rgba(255, 255, 255, 0.97);
    t.glass_edge = rgba(0, 0, 0, 0.42);
    t.scrim = rgba(20, 16, 12, 0.45);
    t.modal_scrim = rgba(20, 16, 12, 0.55);
    t.space = InklingSpacePalette {
        orange: c("#8a4527"),
        green: c("#3b6250"),
        blue: c("#435391"),
        pink: c("#8f4545"),
        purple: c("#6e4a80"),
        yellow: c("#6f571d"),
    };
    t.card.article_muted = c("#4a443d");
    t.card.quote_kicker = c("#4d4530");
    t.card.quote_mark = c("#7d6a2e");
    t.card.quote_text = c("#54461a");
    t.card.post_rule = rgba(15, 20, 25, 0.4);
    t.card.edge = t.border;
    t.card.words_edge = t.border;
    t.item.writing_ink = c("#14110e");
    t.item.code_ink = c("#2a4426");
    t.item.link_ink = c("#6e3517");
    t.item.quote_ink = c("#3f382f");
    t.mascot.body = c("#0f0d0b");
    t
}
