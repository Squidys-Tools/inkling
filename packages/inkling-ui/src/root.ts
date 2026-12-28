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

const htmlClassCache: Partial<Record<Scheme, string>> = {};
const bodyClassCache: Record<string, string> = {};
let rootClassCache: string | undefined;
let activeThemeKey: string | undefined;

function resolvedHtmlClass(scheme: Scheme): string {
  return (htmlClassCache[scheme] ??=
    stylex.props(styles.html, scheme === "light" && styles.light, ...schemeThemes[scheme])
      .className ?? "");
}

function resolvedBodyClass(scheme: Scheme, highContrast: boolean): string {
  const key = highContrast ? `${scheme}:hc` : "base";
  return (bodyClassCache[key] ??=
    stylex.props(styles.body, ...(highContrast ? contrastThemes[scheme] : [])).className ?? "");
}

export function applyRootStyles(root: HTMLElement) {
  applyTheme({ scheme: "dark", highContrast: false });
  rootClassCache ??= stylex.props(styles.root).className ?? "";
  if (root.className !== rootClassCache) root.className = rootClassCache;
}

/**
 * Swaps the palette by class on <html> and <body>, so a change is one style recalculation
 * and one repaint. Every color reads a variable, so nothing else needs to know.
 */
export function applyTheme({ scheme, highContrast }: { scheme: Scheme; highContrast: boolean }) {
  const themeKey = `${scheme}:${highContrast ? 1 : 0}`;
  const htmlClass = resolvedHtmlClass(scheme);
  const bodyClass = resolvedBodyClass(scheme, highContrast);
  if (
    activeThemeKey === themeKey &&
    document.documentElement.className === htmlClass &&
    document.body.className === bodyClass
  ) {
    return;
  }
  activeThemeKey = themeKey;
  if (document.documentElement.className !== htmlClass) {
    document.documentElement.className = htmlClass;
  }
  if (document.body.className !== bodyClass) {
    document.body.className = bodyClass;
  }
}
