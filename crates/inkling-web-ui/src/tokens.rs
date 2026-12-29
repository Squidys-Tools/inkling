//! Emits CSS custom properties directly from `inkling-rune-kit` desktop theme tokens
//! so Inkling's desktop app, marketing site, and future web surfaces share one source of truth.

use std::fmt::Write as _;

use inkling_rune_kit::{InklingThemeMode, InklingTokens, tokens_for};
use rune::Color;

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn css_color(c: Color) -> String {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    if c.a >= 0.999 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("rgba({r}, {g}, {b}, {:.3})", c.a.clamp(0.0, 1.0))
    }
}

fn emit_token_vars(out: &mut String, t: &InklingTokens) {
    let vars = [
        ("--ink-window", t.window),
        ("--ink-app", t.app),
        ("--ink-surface", t.surface),
        ("--ink-sunken", t.sunken),
        ("--ink-raised", t.raised),
        ("--ink-hover", t.hover),
        ("--ink-border", t.border),
        ("--ink-border-strong", t.border_strong),
        ("--ink-text", t.ink),
        ("--ink-text-strong", t.ink_strong),
        ("--ink-text-soft", t.ink_soft),
        ("--ink-muted", t.muted),
        ("--ink-faint", t.faint),
        ("--ink-accent", t.accent),
        ("--ink-accent-strong", t.accent_strong),
        ("--ink-accent-soft", t.accent_soft),
        ("--ink-on-accent", t.on_accent),
        ("--ink-danger", t.danger),
        ("--ink-success", t.success),
        ("--ink-paper", t.card.paper),
        ("--ink-paper-edge", t.card.paper_edge),
        ("--ink-space-orange", t.space.orange),
        ("--ink-space-green", t.space.green),
        ("--ink-space-blue", t.space.blue),
        ("--ink-space-pink", t.space.pink),
        ("--ink-space-purple", t.space.purple),
        ("--ink-space-yellow", t.space.yellow),
    ];
    for (name, color) in vars {
        let _ = writeln!(out, "  {name}: {};", css_color(color));
    }
}

/// Generates `:root` (light editorial paper) and `[data-theme="dark"]` CSS token blocks
/// straight from [`inkling_rune_kit::tokens_for`].
#[must_use]
pub fn render_tokens_css() -> String {
    let light = tokens_for(InklingThemeMode::Light);
    let dark = tokens_for(InklingThemeMode::Dark);

    let mut out = String::with_capacity(2048);
    out.push_str(":root {\n");
    emit_token_vars(&mut out, &light);
    out.push_str("  --ink-cobalt: #1e4fd6;\n");
    out.push_str("  --ink-cobalt-deep: #133598;\n");
    out.push_str("  --ink-lavender: #c8c4f4;\n");
    out.push_str("  --ink-peach: #f5cbb8;\n");
    out.push_str("  --ink-ochre: #edd8a4;\n");
    out.push_str("  --ink-font-sans: 'Epilogue', -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif;\n");
    out.push_str("  --ink-font-serif: 'Iowan Old Style', 'Palatino Linotype', Georgia, serif;\n");
    out.push_str("  --ink-font-mono: ui-monospace, 'SFMono-Regular', Menlo, monospace;\n");
    out.push_str("  --ink-max-w: 1120px;\n");
    out.push_str("  --ink-radius-sm: 8px;\n");
    out.push_str("  --ink-radius-md: 14px;\n");
    out.push_str("  --ink-radius-lg: 20px;\n");
    out.push_str("}\n\n[data-theme=\"dark\"] {\n");
    emit_token_vars(&mut out, &dark);
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_light_and_dark_token_blocks_from_rune_kit() {
        let css = render_tokens_css();
        assert!(css.contains(":root {"));
        assert!(css.contains("[data-theme=\"dark\"] {"));
        assert!(css.contains("--ink-accent:"));
        assert!(css.contains("--ink-surface:"));
    }
}
