import * as stylex from "@stylexjs/stylex";
import {
  bookColor,
  cardColor,
  color,
  itemColor,
  kindColor,
  loadingTone,
  spaceColor,
} from "./tokens.stylex.ts";

// Dark is the defaults in tokens.stylex.ts; light and high contrast override them here, each
// createTheme bound to a plain variable. themes.test.ts checks every text and edge contrast.
// A theme sets every variable in its group, unset ones back to dark's, so light's high
// contrast spreads light's values first.

const lightColorValues = {
  // Also apps/desktop/src/chrome.ts, which paints it before the first frame.
  window: "#e9e4dc",
  app: "#efebe5",
  frame: "#f6f3ee",
  sunken: "#eeeae3",
  surface: "#fbfaf7",
  raised: "#ffffff",
  hover: "#dfd9cf",
  border: "#e0dad1",
  borderStrong: "#c9c0b3",

  ink: "#23201c",
  inkStrong: "#14110e",
  inkSoft: "#3d3832",
  muted: "#665f56",
  faint: "#6b645b",

  accent: "#985130",
  accentStrong: "#843f20",
  accentSoft: "#f3e6dc",
  focusRing: "#a9673f",
  selection: "#efd6c4",
  onAccent: "#fffaf5",
  danger: "#ad4329",
  dangerSoft: "rgba(173, 67, 41, 0.1)",
  captionClose: "#d63b37",
  captionClosePressed: "#b82f2b",
  onCaptionClose: "#ffffff",
  success: "#3d6f56",
  successStrong: "#2d5a43",
  successSoft: "rgba(61, 111, 86, 0.12)",

  glass: "rgba(251, 249, 245, 0.74)",
  glassEdge: "rgba(48, 36, 24, 0.1)",
  glassThin: "rgba(252, 250, 247, 0.8)",
  glassRim: "rgba(48, 36, 24, 0.12)",
  glassSheen: "rgba(255, 255, 255, 0.55)",
  overlayHover: "rgba(48, 36, 24, 0.045)",
  overlayActive: "rgba(48, 36, 24, 0.09)",
  scrollThumb: "rgba(35, 32, 28, 0.28)",
  scrollThumbHot: "rgba(35, 32, 28, 0.44)",
  scrim: "rgba(38, 30, 22, 0.3)",
  modalScrim: "rgba(46, 38, 30, 0.42)",
  shadow: "rgba(60, 44, 28, 0.2)",
  glassLift: "0 4px 16px rgba(45, 35, 25, 0.1)",
  mediaLift: "0 4px 16px rgba(45, 35, 25, 0.1), 0 0 0 1px rgba(48, 36, 24, 0.1)",
  selectedFill: "#ffffff",
  selectedSheen: "rgba(255, 255, 255, 0.9)",
  selectedEdge: "#c9c0b3",
};
const lightColor = stylex.createTheme(color, lightColorValues);

// Space colors and kind hues deepen so a dashed cover outline or a kind's paper still reads
// on the light ground; each keeps its dark counterpart's hue.
const lightSpaceColor = stylex.createTheme(spaceColor, {
  orange: "#a35a35",
  green: "#4f7b66",
  blue: "#5a6aa0",
  pink: "#ad5f5f",
  purple: "#8a619d",
  yellow: "#9a7a2e",
});

const lightKindColor = stylex.createTheme(kindColor, {
  article: "#a35a35",
  image: "#5a6aa0",
  note: "#4c8582",
  pdf: "#ad5f5f",
  quote: "#9a7a2e",
  video: "#8a619d",
  post: "#4f7b66",
  book: "#8f6141",
  file: "#7a7369",
});

// A card with no picture is a light sheet instead of a dark one, a quote's yellow becomes a
// deep ochre, and a post takes X's own light theme. Articles stay on their own paper. Every
// card gets a fine edge, since the ground is as pale as the cards.
const lightCardValues = {
  articleMuted: "#6f675d",
  articleLine: "#d8d1c6",
  stampEdge: "#c99a7c",
  stampInk: "#8a4527",
  quoteKicker: "#7d7151",
  quoteMark: "#b29a55",
  quoteText: "#6b5a22",
  quoteRule: "#cdbb84",
  paper: "#fdfbf7",
  paperLight: "rgba(255, 255, 255, 0.7)",
  paperEdge: "rgba(60, 42, 24, 0.12)",
  paperRim: "rgba(60, 42, 24, 0.07)",
  paperBack: "#efe9e0",
  paperBackFar: "#e4ddd2",
  paperFold: "#e6dfd4",
  paperShadow: "rgba(60, 42, 24, 0.16)",
  postPaper: "#ffffff",
  postRule: "rgba(15, 20, 25, 0.12)",
  hoverShadow: "rgba(60, 42, 24, 0.18)",
  edge: "rgba(60, 42, 24, 0.18)",
  controlEdge: "#c9c0b3",
  tileButton: "rgba(255, 253, 250, 0.86)",
  deleteHover: "#f6ded3",
  deleteInkHover: "#93381c",
  dangerTool: "#ad4f28",
  dangerEdge: "rgba(173, 67, 41, 0.3)",
  dangerOutline: "rgba(173, 67, 41, 0.5)",
  dangerWash: "rgba(173, 67, 41, 0.06)",
  sidebarScrim: "rgba(60, 48, 36, 0.22)",
  dropWash: "rgba(152, 81, 48, 0.1)",
  // Cards of words: a light sheet with a fine warm edge, as the article paper has.
  words: "#fbfaf7",
  wordsEdge: "rgba(26, 23, 20, 0.1)",
};
const lightCardColor = stylex.createTheme(cardColor, lightCardValues);

const lightItemValues = {
  stage: "#ede8e0",
  stageDot: "#e0dad0",
  accentGlow: "rgba(152, 81, 48, 0.12)",
  accentTint: "rgba(152, 81, 48, 0.06)",
  mutedTint: "rgba(102, 95, 86, 0.08)",
  writingInk: "#26221d",
  codeInk: "#3b5a36",
  linkInk: "#8f4c2b",
  linkRule: "#dbb59c",
  quoteRule: "#b97a56",
  quoteInk: "#5c5348",
  swatchEdge: "rgba(35, 32, 28, 0.16)",
};
const lightItemColor = stylex.createTheme(itemColor, lightItemValues);

// A drawn book keeps its cloth and pages; only the shadows it casts lighten.
const lightBookColor = stylex.createTheme(bookColor, {
  drop: "rgba(60, 42, 24, 0.3)",
  floor: "rgba(60, 42, 24, 0.32)",
});

// A new card's cover grows over the theme's surface, with the ring in its ink, and a card
// still waiting is veiled pale rather than dark.
const lightLoadingTone = stylex.createTheme(loadingTone, {
  mosaicBase: "#efebe4",
  ringInk: "#3d3832",
  waitingVeil: "rgba(251, 249, 245, 0.4)",
});

// High contrast keeps each palette's surfaces, cards' papers included, and pushes text, edges
// and copper apart from them: small text passes AAA, and edges and focus rings pass 3:1.
const darkContrastColor = stylex.createTheme(color, {
  border: "#736a61",
  borderStrong: "#8a8075",
  ink: "#fbf7f0",
  inkStrong: "#ffffff",
  inkSoft: "#ece5da",
  muted: "#c4bcb1",
  faint: "#9a938a",
  accent: "#dc9a74",
  accentStrong: "#ebb08e",
  focusRing: "#ebb08e",
  selection: "#6b4632",
  onAccent: "#1a0f08",
  danger: "#ee8f73",
  success: "#9cc2ac",
  successStrong: "#bcdac8",
  glass: "rgba(8, 8, 7, 0.94)",
  glassEdge: "rgba(255, 255, 255, 0.34)",
  glassThin: "rgba(8, 8, 7, 0.95)",
  glassRim: "rgba(255, 255, 255, 0.34)",
  overlayHover: "rgba(255, 255, 255, 0.1)",
  overlayActive: "rgba(255, 255, 255, 0.18)",
  scrollThumb: "rgba(251, 247, 240, 0.55)",
  scrollThumbHot: "rgba(251, 247, 240, 0.75)",
  selectedFill: "rgba(255, 255, 255, 0.18)",
  selectedSheen: "rgba(255, 255, 255, 0.34)",
  selectedEdge: "#8a8075",
});

const darkContrastCardColor = stylex.createTheme(cardColor, {
  // Articles sit on the dark sheet of a card of words, so their muted text is light.
  articleMuted: "#d6cfc4",
  quoteKicker: "#d6d0ae",
  quoteText: "#e6dca4",
  postRule: "rgba(231, 233, 234, 0.35)",
  edge: color.border,
});

const darkContrastSpaceColor = stylex.createTheme(spaceColor, {
  orange: "#d29470",
  green: "#a3c0b1",
  blue: "#aeb9d9",
  pink: "#e0a8a8",
  purple: "#c6a9d3",
  yellow: "#e0cb96",
});

const lightContrastColor = stylex.createTheme(color, {
  ...lightColorValues,
  app: "#f4f1ec",
  frame: "#fffefc",
  sunken: "#f2efe9",
  surface: "#ffffff",
  hover: "#d6cec1",
  border: "#756d62",
  borderStrong: "#5e574e",
  ink: "#0f0d0b",
  inkStrong: "#000000",
  inkSoft: "#26221e",
  muted: "#48423b",
  faint: "#5e574e",
  accent: "#82401d",
  accentStrong: "#6b3214",
  accentSoft: "#f3e3d6",
  focusRing: "#82401d",
  selection: "#e9c8b1",
  onAccent: "#ffffff",
  danger: "#9a3018",
  dangerSoft: "rgba(154, 48, 24, 0.12)",
  success: "#2b5a43",
  successStrong: "#1d4532",
  successSoft: "rgba(43, 90, 67, 0.14)",
  glass: "rgba(255, 255, 255, 0.95)",
  glassEdge: "rgba(0, 0, 0, 0.42)",
  glassThin: "rgba(255, 255, 255, 0.96)",
  glassRim: "rgba(0, 0, 0, 0.42)",
  glassSheen: "rgba(255, 255, 255, 0.6)",
  overlayHover: "rgba(0, 0, 0, 0.07)",
  overlayActive: "rgba(0, 0, 0, 0.13)",
  scrollThumb: "rgba(15, 13, 11, 0.5)",
  scrollThumbHot: "rgba(15, 13, 11, 0.7)",
  scrim: "rgba(20, 16, 12, 0.45)",
  modalScrim: "rgba(20, 16, 12, 0.55)",
  shadow: "rgba(40, 30, 20, 0.3)",
  selectedSheen: "#ffffff",
  selectedEdge: "#5e574e",
});

const lightContrastCardColor = stylex.createTheme(cardColor, {
  ...lightCardValues,
  articleMuted: "#4a443d",
  quoteKicker: "#4d4530",
  quoteMark: "#7d6a2e",
  quoteText: "#54461a",
  postRule: "rgba(15, 20, 25, 0.4)",
  edge: color.border,
});

const lightContrastSpaceColor = stylex.createTheme(spaceColor, {
  orange: "#8a4527",
  green: "#3b6250",
  blue: "#435391",
  pink: "#8f4545",
  purple: "#6e4a80",
  yellow: "#6f571d",
});

const lightContrastItemColor = stylex.createTheme(itemColor, {
  ...lightItemValues,
  writingInk: "#14110e",
  codeInk: "#2a4426",
  linkInk: "#6e3517",
  quoteInk: "#3f382f",
});

export type Scheme = "dark" | "light";

/** The overrides for each scheme, applied to <html>; dark is the variables' defaults. */
export const schemeThemes = {
  dark: [],
  light: [
    lightColor,
    lightSpaceColor,
    lightKindColor,
    lightCardColor,
    lightItemColor,
    lightBookColor,
    lightLoadingTone,
  ],
} as const;

/** High contrast's overrides for each scheme, applied to <body> so they win over the scheme's. */
export const contrastThemes = {
  dark: [darkContrastColor, darkContrastCardColor, darkContrastSpaceColor],
  light: [
    lightContrastColor,
    lightContrastCardColor,
    lightContrastSpaceColor,
    lightContrastItemColor,
  ],
} as const;

export type RgbaColor = readonly [r: number, g: number, b: number, a: number];

const RGBA_COLOR_RE = /^rgba\(([\d.]+), ([\d.]+), ([\d.]+), ([\d.]+)\)$/u;
const HEX_COLOR_RE = /^#[\da-f]{6}$/iu;
const parsedColorCache = new Map<string, RgbaColor>();
const contrastRatioCache = new Map<string, number>();

// Precomputed sRGB-to-linear LUT for integer 0..255 channel values.
const SRGB_LINEAR_LUT = Float64Array.from({ length: 256 }, (_, value) => {
  const c = value / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
});

function linearChannel(value: number): number {
  const rounded = Math.round(value);
  if (rounded === value && rounded >= 0 && rounded <= 255) return SRGB_LINEAR_LUT[rounded]!;
  const c = value / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

/** Parses a #rrggbb hex or rgba(r, g, b, a) string with module-scope memoization. */
export function parseThemeColor(value: string): RgbaColor {
  const cached = parsedColorCache.get(value);
  if (cached) return cached;

  let parsed: RgbaColor;
  const rgba = RGBA_COLOR_RE.exec(value);
  if (rgba) {
    parsed = [Number(rgba[1]), Number(rgba[2]), Number(rgba[3]), Number(rgba[4])];
  } else {
    if (!HEX_COLOR_RE.test(value)) throw new Error(`not a color: ${value}`);
    const hex = Number.parseInt(value.slice(1), 16);
    parsed = [(hex >> 16) & 255, (hex >> 8) & 255, hex & 255, 1];
  }
  parsedColorCache.set(value, parsed);
  return parsed;
}

function relativeLuminance(r: number, g: number, b: number): number {
  return 0.2126 * linearChannel(r) + 0.7152 * linearChannel(g) + 0.0722 * linearChannel(b);
}

/** Computes the WCAG contrast ratio of `top` composited over `ground`, cached per pair. */
export function themeContrastRatio(top: string, ground: string): number {
  const cacheKey = `${top}\0${ground}`;
  const cached = contrastRatioCache.get(cacheKey);
  if (cached !== undefined) return cached;

  const [r, g, b, a] = parseThemeColor(top);
  const [R, G, B] = parseThemeColor(ground);
  const topLum =
    a === 1
      ? relativeLuminance(r, g, b)
      : relativeLuminance(r * a + R * (1 - a), g * a + G * (1 - a), b * a + B * (1 - a));
  const groundLum = relativeLuminance(R, G, B);
  const light = topLum >= groundLum ? topLum : groundLum;
  const dark = topLum >= groundLum ? groundLum : topLum;
  const ratio = (light + 0.05) / (dark + 0.05);
  contrastRatioCache.set(cacheKey, ratio);
  return ratio;
}
