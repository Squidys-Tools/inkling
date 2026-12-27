import * as stylex from "@stylexjs/stylex";

// The marketing site's own palettes, apart from the app's themed tokens in packages/ui.
// With packages/ui/src/tokens.stylex.ts and themes.ts, the only files with color values.

// The marketing site's <meta name="theme-color">, which takes a concrete color: color.window.
export const siteColor = stylex.defineConsts({
  browserChrome: "#000000",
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
