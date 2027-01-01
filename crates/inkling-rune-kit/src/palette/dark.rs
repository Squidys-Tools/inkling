//! Warm charcoal Dark and AAA Dark High-Contrast palettes for Inkling.

use super::{
    InklingCardPalette, InklingItemPalette, InklingKindPalette, InklingMascotPalette,
    InklingSpacePalette, InklingThemeMode, InklingTokens, c, default_book_palette, rgba,
};

#[must_use]
pub(super) fn dark_tokens() -> InklingTokens {
    InklingTokens {
        mode: InklingThemeMode::Dark,
        window: c("#000000"),
        app: c("#0a0a09"),
        frame: c("#0d0c0b"),
        sunken: c("#100f0e"),
        surface: c("#151412"),
        raised: c("#1b1917"),
        hover: c("#221f1c"),
        border: c("#262221"),
        border_strong: c("#3a3531"),
        ink: c("#e5ddd2"),
        ink_strong: c("#f0e9df"),
        ink_soft: c("#c9c1b6"),
        muted: c("#8d867c"),
        faint: c("#5e5850"),
        accent: c("#b0714f"),
        accent_strong: c("#c27f5b"),
        accent_soft: c("#241c16"),
        focus_ring: c("#815944"),
        selection: c("#493327"),
        on_accent: c("#faf6f0"),
        danger: c("#d07055"),
        danger_soft: rgba(208, 112, 85, 0.14),
        success: c("#7fa08d"),
        success_strong: c("#a5c3b1"),
        success_soft: rgba(127, 160, 141, 0.15),
        glass: rgba(12, 11, 10, 0.72),
        glass_thin: rgba(9, 8, 8, 0.84),
        glass_edge: rgba(255, 255, 255, 0.08),
        scrim: rgba(0, 0, 0, 0.5),
        modal_scrim: rgba(8, 8, 7, 0.74),
        space: InklingSpacePalette {
            orange: c("#b0714f"),
            green: c("#7f9a8c"),
            blue: c("#8e9bbf"),
            pink: c("#c98b8b"),
            purple: c("#a88ab5"),
            yellow: c("#c9b27a"),
        },
        kind: InklingKindPalette {
            article: c("#c27f5b"),
            image: c("#8e9bbf"),
            note: c("#9fb9b7"),
            pdf: c("#c98b8b"),
            quote: c("#c9b27a"),
            video: c("#a88ab5"),
            post: c("#7f9a8c"),
            book: c("#b58a6a"),
            file: c("#8d867c"),
        },
        card: InklingCardPalette {
            words: c("#1b1917"),
            words_edge: rgba(255, 244, 228, 0.07),
            paper: c("#1b1916"),
            paper_edge: rgba(255, 244, 228, 0.1),
            paper_back: c("#131210"),
            article_muted: c("#7a7268"),
            article_line: c("#4a4842"),
            stamp_edge: c("#a06b4e"),
            stamp_ink: c("#d98d68"),
            quote_kicker: c("#b3ad8d"),
            quote_mark: c("#c4ba8c"),
            quote_text: c("#d0c68f"),
            quote_rule: c("#81764c"),
            clip_ground: c("#0d0c0b"),
            meta_scrim: rgba(0, 0, 0, 0.75),
            post_paper: c("#08090a"),
            post_rule: rgba(231, 233, 234, 0.14),
            edge: rgba(255, 244, 228, 0.05),
            tile_button: rgba(12, 12, 11, 0.78),
            drop_wash: rgba(176, 113, 79, 0.12),
        },
        book: default_book_palette(),
        item: InklingItemPalette {
            stage: c("#121110"),
            stage_dot: c("#2a2623"),
            pdf_paper: c("#ffffff"),
            accent_glow: rgba(176, 113, 79, 0.12),
            accent_tint: rgba(176, 113, 79, 0.06),
            writing_ink: c("#e9e1d6"),
            code_ink: c("#c9d8c3"),
            link_ink: c("#d7a887"),
            link_rule: c("#6a4c39"),
            quote_rule: c("#9a684c"),
            quote_ink: c("#b6a999"),
        },
        mascot: InklingMascotPalette {
            body: c("#e5ddd2"),
            eye_cutout: c("#0a0a09"),
            notification: c("#3b93f0"),
        },
    }
}

#[must_use]
pub(super) fn dark_high_contrast_tokens() -> InklingTokens {
    let mut t = dark_tokens();
    t.mode = InklingThemeMode::DarkHighContrast;
    t.border = c("#736a61");
    t.border_strong = c("#8a8075");
    t.ink = c("#fbf7f0");
    t.ink_strong = c("#ffffff");
    t.ink_soft = c("#ece5da");
    t.muted = c("#c4bcb1");
    t.faint = c("#9a938a");
    t.accent = c("#dc9a74");
    t.accent_strong = c("#ebb08e");
    t.focus_ring = c("#ebb08e");
    t.selection = c("#6b4632");
    t.on_accent = c("#1a0f08");
    t.danger = c("#ee8f73");
    t.success = c("#9cc2ac");
    t.success_strong = c("#bcdac8");
    t.glass = rgba(8, 8, 7, 0.94);
    t.glass_thin = rgba(8, 8, 7, 0.96);
    t.glass_edge = rgba(255, 255, 255, 0.34);
    t.space = InklingSpacePalette {
        orange: c("#d29470"),
        green: c("#a3c0b1"),
        blue: c("#aeb9d9"),
        pink: c("#e0a8a8"),
        purple: c("#c6a9d3"),
        yellow: c("#e0cb96"),
    };
    t.card.article_muted = c("#d6cfc4");
    t.card.quote_kicker = c("#d6d0ae");
    t.card.quote_text = c("#e6dca4");
    t.card.post_rule = rgba(231, 233, 234, 0.35);
    t.card.edge = t.border;
    t.card.words_edge = t.border;
    t.mascot.body = c("#fbf7f0");
    t
}
