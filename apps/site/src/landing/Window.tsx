import * as stylex from "@stylexjs/stylex";
import { paintColor } from "../tokens.stylex.ts";
import type { ReactNode } from "react";

// Frame for app screenshots and the live browser demo.
export function Window({
  children,
  style,
}: {
  children: ReactNode;
  style?: stylex.StyleXStyles;
}) {
  return <div {...stylex.props(styles.window, style)}>{children}</div>;
}

/** The picture inside a window fills its width. */
export const shot = stylex.create({
  image: { display: "block", width: "100%", height: "auto", maxWidth: "100%" },
});

const styles = stylex.create({
  window: {
    position: "relative",
    overflow: "hidden",
    borderRadius: "16px",
    backgroundColor: paintColor.frame,
    boxShadow: `0 50px 100px -40px ${paintColor.shadow65}, 0 18px 40px -22px ${paintColor.shadow50}, 0 0 0 1px ${paintColor.white07}`,
  },
});
