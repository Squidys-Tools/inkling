import * as stylex from "@stylexjs/stylex";
import { paintColor } from "../tokens.stylex.ts";
import type { ReactNode } from "react";
import { site } from "./site.stylex.ts";

// A frame for real app screenshots.
export function Window({
  title = "inkling",
  bar = true,
  children,
  style,
}: {
  title?: string;
  bar?: boolean;
  children: ReactNode;
  style?: stylex.StyleXStyles;
}) {
  return (
    <div {...stylex.props(styles.window, style)}>
      {bar && (
        <div aria-hidden="true" {...stylex.props(styles.bar)}>
          <i {...stylex.props(styles.dot)} />
          <i {...stylex.props(styles.dot)} />
          <i {...stylex.props(styles.dot)} />
          <span {...stylex.props(styles.title)}>{title}</span>
        </div>
      )}
      {children}
    </div>
  );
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
    boxShadow: `0 50px 100px -40px ${paintColor.shadow65}, 0 18px 40px -22px ${paintColor.shadow50}, 0 0 0 1px ${paintColor.shadow50}`,
  },
  bar: {
    boxSizing: "border-box",
    display: "flex",
    alignItems: "center",
    gap: "7px",
    height: "34px",
    paddingInline: "14px",
    borderBottomWidth: "1px",
    borderBottomStyle: "solid",
    borderBottomColor: paintColor.white07,
    color: paintColor.cream55,
    fontFamily: site.mono,
    fontSize: "11px",
  },
  dot: {
    width: "11px",
    height: "11px",
    borderRadius: "50%",
    backgroundColor: paintColor.cream18,
  },
  title: { marginInline: "auto", transform: "translateX(-27px)" },
});
