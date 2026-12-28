//! Builds `rune_kit::Kit` configured with Inkling's warm editorial palette and tokens.

use rune_kit::{Kit, PaletteFocus, PaletteSeed, Radius, StateColors};

use super::{InklingThemeMode, tokens_for};

/// Builds a complete `rune_kit::Kit` configured with Inkling's warm editorial palette,
/// radii, typography scale, and attached [`InklingTokens`] extension.
#[must_use]
pub fn kit(mode: InklingThemeMode) -> Kit {
    let t = tokens_for(mode);
    let mut k = Kit::from_palette_focus(
        PaletteSeed {
            bg: t.app,
            fg: t.ink,
            accent: t.accent,
        },
        PaletteFocus::Custom(t.focus_ring),
    );

    k.dark = mode.is_dark();
    k.c.page = t.window;
    k.c.bg_base = t.frame;
    k.c.bg_deep = t.app;
    k.c.layer_01 = t.sunken;
    k.c.layer_02 = t.surface;
    k.c.layer_03 = t.raised;
    k.c.layer_04 = t.hover;
    k.c.bg_accent = t.accent;
    k.c.bg_contrast = t.accent;
    k.c.bg_icon_button_contrast = t.accent;
    k.c.text_contrast = t.on_accent;
    k.c.submit_fg = t.on_accent;
    k.c.submit_icon = t.on_accent;
    k.c.text_base = t.ink;
    k.c.text_muted = t.muted;
    k.c.text_faint = t.faint;
    k.c.text_accent = t.accent_strong;
    k.c.icon_base = t.ink_soft;
    k.c.icon_muted = t.muted;
    k.c.icon_faint = t.faint;
    k.c.icon_accent = t.accent_strong;
    k.c.border_muted = t.border;
    k.c.border_base = t.border;
    k.c.border_strong = t.border_strong;
    k.c.border_focus = t.focus_ring;
    k.c.hover = t.hover;
    k.c.scrim = t.modal_scrim;
    k.c.danger = StateColors {
        bg: t.danger_soft,
        border: t.danger,
        fg: t.danger,
        icon: t.danger,
    };
    k.c.success = StateColors {
        bg: t.success_soft,
        border: t.success,
        fg: t.success_strong,
        icon: t.success_strong,
    };

    k.radius = Radius {
        xs: 6.0,
        sm: 9.0,
        md: 12.0,
        lg: 16.0,
        ..k.radius
    };

    k.with_ext(t)
}

#[cfg(test)]
mod tests {
    use super::super::InklingTokens;
    use super::*;

    #[test]
    fn all_four_themes_pass_wcag_contrast_floors() {
        for mode in InklingThemeMode::ALL {
            let t = tokens_for(mode);
            let min_text = if mode.is_high_contrast() { 7.0 } else { 4.5 };
            let ink_on_frame = t.ink.contrast(t.frame);
            assert!(
                ink_on_frame >= min_text,
                "{mode:?} ink/frame contrast {ink_on_frame:.2} < {min_text}"
            );
            let ink_on_surface = t.ink.contrast(t.surface);
            assert!(
                ink_on_surface >= min_text,
                "{mode:?} ink/surface contrast {ink_on_surface:.2} < {min_text}"
            );
            let muted_on_surface = t.muted.contrast(t.surface);
            let min_muted = if mode.is_high_contrast() { 7.0 } else { 4.5 };
            assert!(
                muted_on_surface >= min_muted,
                "{mode:?} muted/surface contrast {muted_on_surface:.2} < {min_muted}"
            );
            if mode.is_high_contrast() {
                let border_on_surface = t.border.contrast(t.surface);
                assert!(
                    border_on_surface >= 3.0,
                    "{mode:?} border/surface contrast {border_on_surface:.2} < 3.0"
                );
            }
        }
    }

    #[test]
    fn kit_attaches_inkling_tokens_extension() {
        for mode in InklingThemeMode::ALL {
            let k = kit(mode);
            let ext = k.ext::<InklingTokens>();
            assert_eq!(ext.mode, mode);
            assert_eq!(k.dark, mode.is_dark());
        }
    }
}
