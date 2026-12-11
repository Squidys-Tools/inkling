import * as stylex from "@stylexjs/stylex";
import { paintColor } from "@inkling/ui/tokens.stylex";
import { site } from "./site.stylex.ts";

// The landing's type: a heavy sans for the words, a Lora italic for the one that matters.
export const type = stylex.create({
  display: {
    margin: 0,
    fontFamily: site.sans,
    fontSize: "clamp(40px, 5.6vw, 84px)",
    fontWeight: 800,
    lineHeight: 0.98,
    letterSpacing: "-0.045em",
    textWrap: "balance",
  },
  title: {
    margin: 0,
    fontFamily: site.sans,
    fontSize: "clamp(24px, 2.4vw, 34px)",
    fontWeight: 750,
    lineHeight: 1.1,
    letterSpacing: "-0.03em",
  },
  accent: {
    fontFamily: site.serif,
    fontStyle: "italic",
    fontWeight: 500,
    letterSpacing: "-0.02em",
  },
  body: { margin: 0, lineHeight: 1.55, textWrap: "pretty" },
  kicker: {
    fontFamily: site.mono,
    fontSize: "12px",
    letterSpacing: "0.14em",
    textTransform: "uppercase",
    color: paintColor.ink64,
  },
});

export const column = stylex.create({
  wrap: { width: "min(1200px, 100% - 48px)", marginInline: "auto" },
});
