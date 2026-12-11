import * as stylex from "@stylexjs/stylex";
import { paintColor } from "@inkling/ui/tokens.stylex";

// What every element of the landing starts from.
export const base = stylex.create({
  link: { color: "inherit", textDecoration: "none" },
  focus: {
    outline: { default: "none", ":focus-visible": `2px solid ${paintColor.copper}` },
    outlineOffset: "3px",
  },
  button: {
    padding: 0,
    borderStyle: "none",
    backgroundColor: "transparent",
    color: "inherit",
    fontFamily: "inherit",
    fontSize: "inherit",
    fontWeight: "inherit",
    cursor: "pointer",
  },
  picture: { display: "block", maxWidth: "100%" },
  flush: { margin: 0 },
});
