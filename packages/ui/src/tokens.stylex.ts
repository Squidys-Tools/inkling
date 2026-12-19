import * as stylex from "@stylexjs/stylex";

// With themes.ts, the only app files allowed to hold color values; the defaults here are the
// dark palette and themes.ts overrides them for light and high contrast. Components pick a
// role, never a hex. Roles are named for what they mark, so a surface never borrows an ink color.
export const color = stylex.defineVars({
  // Also apps/desktop/src/chrome.ts, which paints it before the first frame.
  window: "#000000",
  app: "#0a0a09",
  frame: "#0d0c0b",
  sunken: "#100f0e",
  surface: "#161412",
  raised: "#1b1917",
  hover: "#221f1c",
  border: "#262221",
  borderStrong: "#3a3531",

  ink: "#e5ddd2",
  inkStrong: "#f0e9df",
  inkSoft: "#c9c1b6",
  muted: "#8d867c",
  faint: "#5e5850",

  accent: "#b0714f",
  accentStrong: "#c27f5b",
  accentSoft: "#241c16",
  focusRing: "#815944",
  selection: "#493327",
  onAccent: "#faf6f0",
  danger: "#d07055",
  dangerSoft: "rgba(208, 112, 85, 0.14)",
  // The chosen inset-caption close hover, distinct from in-content destructive actions.
  captionClose: "#d63b37",
  captionClosePressed: "#b82f2b",
  onCaptionClose: "#ffffff",
  success: "#7fa08d",
  successStrong: "#a5c3b1",
  successSoft: "rgba(127, 160, 141, 0.15)",

  glass: "rgba(12, 11, 10, 0.62)",
  glassEdge: "rgba(255, 255, 255, 0.08)",
  // Glass controls over the library and media (search, filter chips): a heavy blur under a dark tint.
  glassThin: "rgba(9, 8, 8, 0.76)",
  glassRim: "rgba(255, 255, 255, 0.1)",
  glassSheen: "rgba(255, 255, 255, 0.06)",
  overlayHover: "rgba(255, 255, 255, 0.04)",
  overlayActive: "rgba(255, 255, 255, 0.08)",
  // An overlay scrollbar's pill: ink at 30%, and 46% under the pointer.
  scrollThumb: "rgba(229, 221, 210, 0.3)",
  scrollThumbHot: "rgba(229, 221, 210, 0.46)",
  scrim: "rgba(0, 0, 0, 0.5)",
  // The settings sheet dims the library under it harder than a small dialog does.
  modalScrim: "rgba(8, 8, 7, 0.74)",
  shadow: "rgba(0, 0, 0, 0.55)",
});

// The marketing site's <meta name="theme-color">, which takes a concrete color: color.window.
export const siteColor = stylex.defineConsts({
  browserChrome: "#000000",
});

// The marketing landing page keeps its own neutral palette, apart from the app's warm one.
// The privacy section is a light sheet inside the dark page.
export const landingColor = stylex.defineVars({
  paper: "#141414",
  ink: "#f4f2ed",
  surface: "#292929",
  surfaceAlt: "#1c1c1c",
  muted: "#b0aeaa",
  mutedDeep: "#8a8883",
  edgeSoft: "rgba(244, 242, 237, 0.07)",
  demo: "#121212",
  controlHover: "#3b3b3b",
  closeHover: "rgba(0, 0, 0, 0.1)",
  sheet: "#f4f2ed",
  sheetInk: "#1b1b1b",
  sheetMuted: "#56534f",
  sheetDisc: "#e4e1db",
  sheetRule: "rgba(27, 27, 27, 0.12)",
});

// The marketing site's painted palette: a cobalt sky over a peach horizon, warm paper and ink.
// A translucent step is named by its opacity, so cream12 is cream at 12%.
export const paintColor = stylex.defineVars({
  ink: "#14110f",
  paper: "#f6f1e8",
  paperDeep: "#ede5d6",
  cream: "#fbf6ec",
  night: "#050505",
  frame: "#0c0b0a",
  cobalt: "#2c3bc4",
  lavender: "#b3adee",
  peach: "#f4a77f",
  ochre: "#dba642",
  copper: "#d9784a",
  blot: "#e5ddd2",
  blotEye: "#fffaf0",
  white: "#ffffff",
  black: "#000000",

  cream03: "rgba(251, 246, 236, 0.03)",
  cream05: "rgba(251, 246, 236, 0.05)",
  cream07: "rgba(251, 246, 236, 0.07)",
  cream09: "rgba(251, 246, 236, 0.09)",
  cream10: "rgba(251, 246, 236, 0.1)",
  cream12: "rgba(251, 246, 236, 0.12)",
  cream18: "rgba(251, 246, 236, 0.18)",
  cream20: "rgba(251, 246, 236, 0.2)",
  cream30: "rgba(251, 246, 236, 0.3)",
  cream50: "rgba(251, 246, 236, 0.5)",
  cream55: "rgba(251, 246, 236, 0.55)",
  cream62: "rgba(251, 246, 236, 0.62)",
  cream72: "rgba(251, 246, 236, 0.72)",
  cream78: "rgba(251, 246, 236, 0.78)",
  cream84: "rgba(251, 246, 236, 0.84)",
  cream94: "rgba(251, 246, 236, 0.94)",
  paper86: "rgba(246, 241, 232, 0.86)",

  ink07: "rgba(20, 17, 15, 0.07)",
  ink12: "rgba(20, 17, 15, 0.12)",
  ink22: "rgba(20, 17, 15, 0.22)",
  ink60: "rgba(20, 17, 15, 0.6)",
  ink64: "rgba(20, 17, 15, 0.64)",
  ink76: "rgba(20, 17, 15, 0.76)",

  // The deep indigo that sits behind words on the painted sky.
  dusk40: "rgba(22, 18, 66, 0.4)",
  dusk46: "rgba(22, 18, 66, 0.46)",
  dusk80: "rgba(22, 18, 66, 0.8)",
  dusk82: "rgba(22, 18, 66, 0.82)",
  pool34: "rgba(26, 20, 84, 0.34)",
  pool66: "rgba(26, 20, 84, 0.66)",
  haze40: "rgba(24, 20, 90, 0.4)",
  haze70: "rgba(24, 20, 90, 0.7)",
  indigo55: "rgba(44, 30, 120, 0.55)",

  shadow30: "rgba(20, 10, 40, 0.3)",
  shadow45: "rgba(20, 10, 40, 0.45)",
  shadow50: "rgba(20, 10, 40, 0.5)",
  shadow60: "rgba(20, 10, 40, 0.6)",
  shadow65: "rgba(20, 10, 40, 0.65)",
  shadow75: "rgba(20, 10, 40, 0.75)",
  umber50: "rgba(60, 40, 20, 0.5)",
  umber70: "rgba(60, 40, 20, 0.7)",

  cobalt50: "rgba(44, 59, 196, 0.5)",
  lavender13: "rgba(179, 173, 238, 0.13)",
  lavender24: "rgba(179, 173, 238, 0.24)",

  black35: "rgba(0, 0, 0, 0.35)",
  black50: "rgba(0, 0, 0, 0.5)",
  black72: "rgba(0, 0, 0, 0.72)",
  black80: "rgba(0, 0, 0, 0.8)",
  black85: "rgba(0, 0, 0, 0.85)",
  white05: "rgba(255, 255, 255, 0.05)",
  white06: "rgba(255, 255, 255, 0.06)",
  white07: "rgba(255, 255, 255, 0.07)",
  white55: "rgba(255, 255, 255, 0.55)",

  // The navigation's frosted dark paper: the bar once the page scrolls, and its dropdowns.
  bar: "rgba(27, 25, 22, 0.78)",
  sheet: "rgba(27, 25, 22, 0.92)",
  dim: "rgba(12, 10, 9, 0.62)",

  // The two shades that break up the black of the page-change pixels.
  pixelLift: "#0e0e0e",
  pixelDeep: "#070707",
});

// The paper of a quote, a PDF and a screenshot on the marketing site's cards.
export const siteCardColor = stylex.defineVars({
  quote: "#f1e9fb",
  pdf: "#fdf0e6",
  screenshot: "#12141f",
  check: "#8be0a4",
});

export const spaceColor = stylex.defineVars({
  orange: "#b0714f",
  green: "#7f9a8c",
  blue: "#8e9bbf",
  pink: "#c98b8b",
  purple: "#a88ab5",
  yellow: "#c9b27a",
});

// The Settings breakdown and the paper a card draws when it has no picture paint each card
// kind in its own hue, drawn from the Space palette and the card paper tones.
export const kindColor = stylex.defineVars({
  article: "#c27f5b",
  image: "#8e9bbf",
  note: "#9fb9b7",
  pdf: "#c98b8b",
  quote: "#c9b27a",
  video: "#a88ab5",
  post: "#7f9a8c",
  book: "#b58a6a",
  file: "#8d867c",
});

// A book card: the cloth of a book with no cover image and its foil type, the page block
// behind the cover, the hinge's shading and the glow behind a book that has no palette yet.
export const bookColor = stylex.defineVars({
  clothRust: "#5b2f2a",
  clothTeal: "#1f4a4a",
  clothNavy: "#26304a",
  clothOlive: "#45452a",
  clothPlum: "#44283d",
  foil: "#e6c48c",
  foilFaint: "rgba(230, 196, 140, 0.5)",
  page: "#efe7d7",
  pageLine: "#d0c6b3",
  hingeShade: "rgba(0, 0, 0, 0.34)",
  hingeLight: "rgba(255, 255, 255, 0.16)",
  drop: "rgba(0, 0, 0, 0.55)",
  glow: "rgba(181, 138, 106, 0.22)",
  // Mixed into a cover's color so its spine reads as the darker cloth under the jacket.
  spineShade: "#0b0c10",
  floor: "rgba(0, 0, 0, 0.7)",
});

// Body text is each system's own UI face; display, numbers and quotes are bundled
// so headings look the same on all three systems.
export const font = stylex.defineVars({
  body: 'system-ui, -apple-system, "Segoe UI", "Noto Sans", sans-serif',
  display: '"DM Sans Variable", system-ui, sans-serif',
  mono: '"DM Mono", ui-monospace, "SF Mono", Consolas, monospace',
  quote: '"Libre Baskerville", Georgia, serif',
  // Long-form writing in Focus Mode.
  writing: '"Source Serif 4", Georgia, serif',
});

// A modular scale on a 13px base, the size of a sidebar row.
export const text = stylex.defineVars({
  xs: "11px",
  sm: "12px",
  md: "13px",
  lg: "15px",
  xl: "18px",
  xxl: "24px",
});

// A 4px grid.
export const space = stylex.defineVars({
  s1: "4px",
  s2: "8px",
  s3: "12px",
  s4: "16px",
  s5: "20px",
  s6: "24px",
  s8: "32px",
  s10: "40px",
  s12: "48px",
});

export const radius = stylex.defineVars({
  control: "9px",
  tile: "12px",
  panel: "14px",
  frame: "16px",
  card: "20px",
  overlay: "24px",
  round: "999px",
});

// Durations drop to zero under the system's reduced-motion setting, so no
// component has to check it.
const reduced = "@media (prefers-reduced-motion: reduce)";
export const motion = stylex.defineVars({
  micro: { default: "150ms", [reduced]: "0s" },
  mascot: { default: "250ms", [reduced]: "0s" },
  reveal: { default: "200ms", [reduced]: "0s" },
  layout: { default: "300ms", [reduced]: "0s" },
  delight: { default: "400ms", [reduced]: "0s" },
  standard: "cubic-bezier(0.4, 0, 0.2, 1)",
  enter: "cubic-bezier(0.2, 0, 0, 1)",
  exit: "cubic-bezier(0.4, 0, 1, 1)",
  // A soft overshoot for controls that settle like liquid.
  spring: "cubic-bezier(0.34, 1.4, 0.64, 1)",
});

export const layout = stylex.defineVars({
  titlebar: "32px",
});

// The mascot draws on a canvas, which takes concrete colors, not CSS variables,
// so these are constants. `body` is color.ink: the sidebar mascot is ink on the dark window.
// On the light window it takes the dark body of its portrait, so it stays an ink blot.
export const mascotColor = stylex.defineConsts({
  body: "#e5ddd2",
  bodyLight: "#2b2623",
  notification: "#3b93f0",
  portraitInk: "#2b2623",
  portraitPaper: "#e5ddd2",
  // The marketing site's blot tones: an ink body with paper eyes, and a cream one with ink eyes.
  siteInk: "#14110f",
  siteEye: "#fffaf0",
  siteCream: "#fbf6ec",
});

// The library's card treatments and the controls around the grid. Each card kind
// keeps its own paper and ink, so these are roles of a card, not of the app.
export const cardColor = stylex.defineVars({
  articlePaper: "#ece6dc",
  articleInk: "#1a1714",
  articleMuted: "#7a7268",
  articleRule: "rgba(26, 23, 20, 0.12)",
  articleLine: "#4a4842",
  stampEdge: "#a06b4e",
  stampInk: "#d98d68",
  quoteKicker: "#b3ad8d",
  quoteMark: "#c4ba8c",
  quoteText: "#d0c68f",
  quoteRule: "#81764c",
  // A card with no picture draws a dark sheet of paper, with older sheets stacked behind it.
  paper: "#1b1916",
  paperLight: "rgba(255, 244, 228, 0.035)",
  paperEdge: "rgba(255, 244, 228, 0.1)",
  paperRim: "rgba(255, 244, 228, 0.045)",
  paperBack: "#131210",
  paperBackFar: "#0d0c0b",
  paperFold: "#2b2723",
  paperShadow: "rgba(0, 0, 0, 0.5)",
  // A post is drawn in X's dark theme: near black, below the library sheet like the other dark cards.
  postPaper: "#08090a",
  postInk: "#e7e9ea",
  postMuted: "#71767b",
  postAvatar: "#2f3336",
  postRule: "rgba(231, 233, 234, 0.14)",
  postLink: "#1d9bf0",
  postBar: "rgba(231, 233, 234, 0.08)",
  postBarWin: "rgba(29, 155, 240, 0.32)",
  // The paper of X's dark embed, its blue "Dim" theme; XPostFrame blends it out to postPaper.
  xDimPaper: "#15202b",
  verifiedBlue: "#1d9bf0",
  verifiedGold: "#c9a54e",
  verifiedCheck: "#ffffff",
  hoverShadow: "rgba(0, 0, 0, 0.4)",
  controlEdge: "#4a4842",
  tileButton: "rgba(12, 12, 11, 0.72)",
  deleteHover: "#3a251d",
  deleteInkHover: "#f0b095",
  dangerTool: "#e08a5e",
  dangerEdge: "rgba(208, 112, 85, 0.28)",
  dangerOutline: "rgba(208, 112, 85, 0.5)",
  dangerWash: "rgba(208, 112, 85, 0.06)",
  sidebarScrim: "rgba(10, 10, 9, 0.48)",
  dropWash: "rgba(176, 113, 79, 0.1)",
});

// A card's loading states. The ring and mosaic draw on a canvas and the beam's
// gradients mix these in CSS, so both take constants rather than variables.
export const loadingColor = stylex.defineConsts({
  ringInk: "#dad1c4",
  mosaicBase: "#161412",
  ringEdge: "rgba(218, 209, 196, 0.3)",
  ringGlow: "rgba(218, 209, 196, 0.1)",
  beamTint: "#b4b4b4",
  beamTintDeep: "#8c8c8c",
  beamTintSoft: "rgba(180, 180, 180, 0.225)",
  beamTintDeepSoft: "rgba(140, 140, 140, 0.225)",
  beamLightFaint: "rgba(255, 255, 255, 0.1)",
  beamLightSoft: "rgba(255, 255, 255, 0.35)",
  beamLightMid: "rgba(255, 255, 255, 0.6)",
  beamLightStrong: "rgba(255, 255, 255, 0.85)",
  beamMask: "#000000",
  failedGrey: "#808080",
  waitingVeil: "rgba(18, 17, 16, 0.34)",
  failedVeil: "rgba(18, 17, 16, 0.52)",
  failedEdge: "#34302d",
});

// The item view's stage, the reader and the note editor.
export const itemColor = stylex.defineVars({
  stage: "#121110",
  stageDot: "#2a2623",
  pdfPaper: "#ffffff",
  accentGlow: "rgba(176, 113, 79, 0.12)",
  accentTint: "rgba(176, 113, 79, 0.05)",
  mutedTint: "rgba(141, 134, 124, 0.08)",
  writingInk: "#e9e1d6",
  codeInk: "#c9d8c3",
  linkInk: "#d7a887",
  linkRule: "#6a4c39",
  quoteRule: "#9a684c",
  quoteInk: "#b6a999",
  swatchEdge: "rgba(229, 221, 210, 0.14)",
});

// The welcome screens' demos: a paper receipt read by a scan beam, and mini
// video cards with their play button and duration badge.
export const onboardingColor = stylex.defineVars({
  receiptPaper: "#f1eadc",
  receiptInk: "#3a332d",
  receiptStrong: "#2a2420",
  receiptMuted: "#7a7266",
  receiptRule: "#c9bfae",
  scanWash: "rgba(176, 113, 79, 0.32)",
  scanGlow: "rgba(176, 113, 79, 0.55)",
  matchWash: "rgba(176, 113, 79, 0.28)",
  deepShadow: "rgba(0, 0, 0, 0.7)",
  softShadow: "rgba(0, 0, 0, 0.45)",
  videoScrimTop: "rgba(12, 12, 10, 0.02)",
  videoScrimBottom: "rgba(12, 12, 10, 0.5)",
  playButton: "rgba(18, 18, 16, 0.78)",
  playInk: "#f2ede2",
  playEdge: "rgba(255, 255, 255, 0.22)",
  badge: "rgba(14, 14, 12, 0.72)",
  badgeInk: "#d8d2c6",
});

// The site home's drawn file icons in the Spaces feed and the live dot on the demo.
export const homeColor = stylex.defineVars({
  pdfMark: "#d9582f",
  pdfLines: "#b9a595",
  shotButton: "#3b5bff",
  shotHeading: "#2b2f3a",
  shotLines: "#c4c8d4",
  live: "#3b93f0",
});

// The site's inner pages: the wave that runs through a heading's letters, which JavaScript
// tweens and so takes as a constant, the dark face of the download cards, and the fade that
// lifts their picture out of the black.
export const pageColor = stylex.defineConsts({
  wave: "#ff8a4c",
  cardMedia: "#1a1714",
  night0: "rgba(5, 5, 5, 0)",
  cream45: "rgba(251, 246, 236, 0.45)",
  cream70: "rgba(251, 246, 236, 0.7)",
});

// The Fly section's card shadow and the faded edge of the clearing behind its heading.
export const flyColor = stylex.defineVars({
  shadow: "rgba(40, 24, 12, 0.5)",
  paperClear: "rgba(246, 241, 232, 0)",
});

export const downloadColor = stylex.defineVars({
  shade:
    "radial-gradient(ellipse 60% 70% at center, rgba(16,12,45,.76), rgba(16,12,45,.36) 53%, transparent 90%), linear-gradient(rgba(5,5,5,.63), rgba(5,5,5,.12) 55%, rgba(5,5,5,.63))",
  blotShadow: "rgba(19,14,70,.4)",
  titleShadow: "rgba(18,14,61,.36)",
  metaShadow: "#140d25",
  chooser: "rgba(12,11,18,.8)",
  buttonShadow: "#140d25a6",
  underline: "#fbf6ec77",
});

export const galleryColor = stylex.defineVars({
  reader: "rgba(5,5,20,.3)",
  shade: "rgba(5,5,5,.56)",
  backdrop: "#050505cc",
  tile: "#201e1d",
  veil: "#000",
  sweep:
    "linear-gradient(90deg,#fbf6ec 0%,#fbf6ec 33.33%,#ffe0b8 40%,#f3bf91 45%,#e7a278 50%,#d5886b 55%,#bd7270 60%,transparent 66.67%,transparent 100%)",
});
