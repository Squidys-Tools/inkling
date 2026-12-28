import * as stylex from "@stylexjs/stylex";
import { paintColor as c } from "../tokens.stylex.ts";
import { media, site } from "../landing/site.stylex.ts";

// The inner pages' paper: chapters divided by hairlines, a numbered heading held on the left
// while its text scrolls on the right, as the changelog holds its version numbers.
export const narrow = "@media (max-width: 820px)";

export const paper = stylex.create({
  section: {
    backgroundColor: c.paper,
    color: c.ink,
    paddingTop: { default: "clamp(48px, 7vw, 96px)", [narrow]: "40px" },
    paddingBottom: { default: "clamp(80px, 10vw, 140px)", [narrow]: "72px" },
  },
  // The page's opening sentence, set large beside a small label.
  opening: {
    display: "grid",
    gridTemplateColumns: { default: "minmax(200px, 320px) minmax(0, 1fr)", [narrow]: "1fr" },
    columnGap: "64px",
    rowGap: "16px",
    paddingBottom: { default: "72px", [narrow]: "48px" },
  },
  lede: {
    margin: 0,
    maxWidth: "26ch",
    fontSize: "clamp(28px, 3.3vw, 46px)",
    fontWeight: 750,
    lineHeight: 1.14,
    letterSpacing: "-0.035em",
    textWrap: "pretty",
  },
  ledeSoft: { color: c.ink60 },
  kicker: {
    margin: 0,
    paddingTop: { default: "12px", [narrow]: 0 },
    fontFamily: site.mono,
    fontSize: "12px",
    letterSpacing: "0.14em",
    textTransform: "uppercase",
    color: c.ink64,
  },
});

export const chapter = stylex.create({
  row: {
    display: "grid",
    gridTemplateColumns: { default: "minmax(200px, 320px) minmax(0, 1fr)", [narrow]: "1fr" },
    columnGap: "64px",
    rowGap: "18px",
    paddingBlock: { default: "56px", [narrow]: "36px" },
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: c.ink12,
    scrollMarginTop: "96px",
  },
  aside: {
    position: { default: "sticky", [narrow]: "static" },
    top: "108px",
    alignSelf: "start",
  },
  number: {
    display: "block",
    fontFamily: site.mono,
    fontSize: "12px",
    letterSpacing: "0.14em",
    color: c.copper,
  },
  heading: {
    marginTop: "14px",
    marginBottom: 0,
    marginInline: 0,
    maxWidth: "12ch",
    fontSize: "clamp(28px, 3vw, 42px)",
    fontWeight: 800,
    lineHeight: 1.04,
    letterSpacing: "-0.042em",
    textWrap: "balance",
  },
  accent: {
    fontFamily: site.serif,
    fontStyle: "italic",
    fontWeight: 500,
    letterSpacing: "-0.02em",
  },
  body: {
    display: "flex",
    flexDirection: "column",
    gap: "20px",
    minWidth: 0,
    paddingTop: { default: "26px", [narrow]: 0 },
  },
  text: {
    margin: 0,
    maxWidth: "60ch",
    fontSize: "clamp(17px, 1.4vw, 19.5px)",
    lineHeight: 1.6,
    letterSpacing: "-0.006em",
    color: c.ink76,
    textWrap: "pretty",
  },
  strong: { color: c.ink, fontWeight: 650 },
  // A short sheet of facts under the text: a mono label and a plain answer on each hairline.
  facts: {
    display: "grid",
    marginTop: "8px",
    marginBottom: 0,
    marginInline: 0,
    maxWidth: "640px",
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: c.ink12,
  },
  fact: {
    display: "grid",
    gridTemplateColumns: { default: "minmax(130px, 200px) minmax(0, 1fr)", [media.phone]: "1fr" },
    columnGap: "24px",
    rowGap: "4px",
    alignItems: "baseline",
    paddingBlock: "14px",
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: c.ink12,
  },
  term: {
    fontFamily: site.mono,
    fontSize: "11.5px",
    letterSpacing: "0.12em",
    textTransform: "uppercase",
    color: c.ink64,
  },
  value: { margin: 0, fontSize: "16px", lineHeight: 1.45, fontWeight: 550 },
  code: {
    fontFamily: site.mono,
    fontSize: "0.9em",
    letterSpacing: 0,
    overflowWrap: "anywhere",
  },
});

export const links = stylex.create({
  row: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    columnGap: "26px",
    rowGap: "12px",
    marginTop: "6px",
  },
  inline: {
    display: "inline-flex",
    alignItems: "center",
    gap: "5px",
    color: { default: c.ink, ":hover": c.cobalt },
    fontWeight: 600,
    fontSize: "15.5px",
    textDecorationLine: "underline",
    textDecorationThickness: "1px",
    textUnderlineOffset: "5px",
    textDecorationColor: { default: c.ink22, ":hover": "currentColor" },
    transitionProperty: "color, text-decoration-color",
    transitionDuration: ".25s",
    outline: { default: "none", ":focus-visible": `2px solid ${c.copper}` },
    outlineOffset: "4px",
    borderRadius: "3px",
  },
  // The same link on the painted dark tops.
  night: {
    color: { default: c.cream84, ":hover": c.cream },
    textDecorationColor: { default: c.cream30, ":hover": "currentColor" },
    outline: { default: "none", ":focus-visible": `2px solid ${c.peach}` },
  },
});
