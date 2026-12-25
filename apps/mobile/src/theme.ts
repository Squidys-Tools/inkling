/* oxlint-disable inkling/no-color-literals -- React Native cannot consume the web StyleX variables, so this is the mobile token source mirrored from them. */
import type { DemoItemKind } from "./demoData";

export const colors = {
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
  selection: "#493327",
  success: "#7fa08d",
  paper: "#1b1916",
  paperEdge: "rgba(255, 244, 228, 0.1)",
  playScrim: "rgba(0, 0, 0, 0.56)",
  bookPaper: "#17110f",
  bookFoil: "#e6c48c",
  quoteMark: "#c4ba8c",
  quoteInk: "#d0c68f",
  switcherGlass: "rgba(22, 20, 18, 0.94)",
  shadow: "#000",
  scrim: "rgba(0, 0, 0, 0.68)",
};

export const kindColors: Record<DemoItemKind, string> = {
  article: "#c27f5b",
  image: "#8e9bbf",
  note: "#9fb9b7",
  quote: "#c9b27a",
  pdf: "#c98b8b",
  video: "#a88ab5",
  post: "#7f9a8c",
  book: "#b58a6a",
  file: "#8d867c",
};

export const kindLabels: Record<DemoItemKind, string> = {
  article: "Article",
  image: "Image",
  note: "Note",
  quote: "Quote",
  pdf: "PDF",
  video: "Video",
  post: "Post",
  book: "Book",
  file: "File",
};
