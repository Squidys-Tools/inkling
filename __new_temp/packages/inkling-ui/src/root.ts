import * as stylex from "@stylexjs/stylex";
import { contrastThemes, type Scheme, schemeThemes } from "./themes.ts";
import { color, font } from "./tokens.stylex.ts";

// StyleX has no global selectors, so the document-level reset goes on <html>
// and <body> directly. Everything else is styled where it renders.
const styles = stylex.create({
  html: {
    height: "100%",
    colorScheme: "dark",
    backgroundColor: color.window,
    color: color.ink,
    fontFamily: font.body,
    fontSynthesis: "none",
    textRendering: "optimizeLegibility",
    WebkitFontSmoothing: "antialiased",
  },
  // Native scrollbars, form controls and the caret follow the scheme.
  light: { colorScheme: "light" },
  body: {
    height: "100%",
    margin: 0,
    overflow: "hidden",
  },
  root: {
    height: "100%",
  },
});

export function applyRootStyles(root: HTMLElement) {
  applyTheme({ scheme: "dark", highContrast: false });
  root.className = stylex.props(styles.root).className ?? "";
}

/**
 * Swaps the palette by class on <html> and <body>, so a change is one style recalculation
 * and one repaint. Every color reads a variable, so nothing else needs to know.
 */
export function applyTheme({ scheme, highContrast }: { scheme: Scheme; highContrast: boolean }) {
  document.documentElement.className =
    stylex.props(styles.html, scheme === "light" && styles.light, ...schemeThemes[scheme])
      .className ?? "";
  document.body.className =
    stylex.props(styles.body, ...(highContrast ? contrastThemes[scheme] : [])).className ?? "";
}
