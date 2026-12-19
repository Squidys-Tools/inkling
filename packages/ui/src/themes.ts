import * as stylex from "@stylexjs/stylex";
import {
  bookColor,
  cardColor,
  color,
  itemColor,
  kindColor,
  onboardingColor,
  spaceColor,
} from "./tokens.stylex.ts";

// Dark is the defaults in tokens.stylex.ts; light and high contrast override them here.
// Light keeps dark's warm hue and order of surfaces, from the deepest window up to paper
// white. themes.test.ts checks every text and focus color's contrast, so tune against it.
// createTheme must be bound to a plain variable, so each override gets one.

const lightColor = stylex.createTheme(color, {
  // Also apps/desktop/src/chrome.ts, which paints it before the first frame.
  window: "#e9e4dc",
  app: "#efebe5",
  frame: "#f6f3ee",
  sunken: "#eeeae3",
  surface: "#fbfaf7",
  raised: "#ffffff",
  hover: "#e7e2da",
  border: "#e0dad1",
  borderStrong: "#c9c0b3",

  ink: "#23201c",
  inkStrong: "#14110e",
  inkSoft: "#3d3832",
  muted: "#665f56",
  faint: "#9a9288",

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
});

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

// A card with no picture is a light sheet instead of a dark one, and a quote's yellow becomes
// a deep ochre. Posts stay in X's dark theme and articles stay on their own paper: a card's
// paper belongs to the card, not to the app.
const lightCardColor = stylex.createTheme(cardColor, {
  articlePaper: "#fffdf9",
  articleInk: "#1a1714",
  articleMuted: "#6f675d",
  articleRule: "rgba(26, 23, 20, 0.1)",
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
  hoverShadow: "rgba(60, 42, 24, 0.18)",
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
});

const lightItemColor = stylex.createTheme(itemColor, {
  stage: "#ede8e0",
  stageDot: "#d4ccc0",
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
});

// A drawn book keeps its cloth and pages; only the shadows it casts lighten.
const lightBookColor = stylex.createTheme(bookColor, {
  drop: "rgba(60, 42, 24, 0.3)",
  floor: "rgba(60, 42, 24, 0.32)",
});

const lightOnboardingColor = stylex.createTheme(onboardingColor, {
  deepShadow: "rgba(60, 42, 24, 0.3)",
  softShadow: "rgba(60, 42, 24, 0.2)",
});

// High contrast keeps each palette's surfaces and pushes text, edges and copper apart from them:
// body text and muted text pass AAA, and edges and focus rings pass 3:1.
const darkContrastColor = stylex.createTheme(color, {
  border: "#5a534c",
  borderStrong: "#857b70",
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
});

const lightContrastColor = stylex.createTheme(color, {
  window: "#e9e4dc",
  app: "#f4f1ec",
  frame: "#fffefc",
  sunken: "#f2efe9",
  surface: "#ffffff",
  raised: "#ffffff",
  hover: "#e9e4dc",
  border: "#8f877b",
  borderStrong: "#5e574e",
  ink: "#0f0d0b",
  inkStrong: "#000000",
  inkSoft: "#26221e",
  muted: "#48423b",
  faint: "#6b645b",
  accent: "#82401d",
  accentStrong: "#6b3214",
  accentSoft: "#f3e3d6",
  focusRing: "#82401d",
  selection: "#e9c8b1",
  onAccent: "#ffffff",
  danger: "#9a3018",
  dangerSoft: "rgba(154, 48, 24, 0.12)",
  captionClose: "#d63b37",
  captionClosePressed: "#b82f2b",
  onCaptionClose: "#ffffff",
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
    lightOnboardingColor,
  ],
} as const;

/** High contrast's overrides for each scheme, applied to <body> so they win over the scheme's. */
export const contrastThemes = {
  dark: [darkContrastColor],
  light: [lightContrastColor],
} as const;
