import * as stylex from "@stylexjs/stylex";
import { paintColor } from "../tokens.stylex.ts";
import type { ReactNode } from "react";
import type { MascotPose } from "../../../renderer/src/mascot/player.ts";
import { media, site } from "../landing/site.stylex.ts";
import { column, type } from "../landing/type.ts";
import { LiveBlot, pose } from "./LiveBlot.tsx";

export const dissolve = {
  "data-st-03": "30",
  "data-st-mobile-resolution": "10",
  "data-st-height": "16vh",
  "data-st-start": "bottom 80%",
};

export function PageTop({
  title,
  accent,
  text,
  mood = pose.calm,
  flush = false,
  children,
}: {
  title: string;
  accent: string;
  text?: string;
  mood?: MascotPose;
  flush?: boolean;
  children?: ReactNode;
}) {
  return (
    <header
      {...(flush ? {} : dissolve)}
      {...stylex.props(pageStyles.dark, pageStyles.top, !flush && pageStyles.pixels)}
    >
      <div {...stylex.props(column.wrap, pageStyles.center)}>
        <LiveBlot pose={mood} size={150} follow style={pageStyles.blot} />
        <h1 data-reveal-03="" {...stylex.props(type.display, pageStyles.display)}>
          {title} <em {...stylex.props(type.accent, pageStyles.accent)}>{accent}</em>
        </h1>
        {text && (
          <p
            data-reveal-03=""
            data-delay="0.4"
            data-stagger="0.018"
            {...stylex.props(pageStyles.intro)}
          >
            {text}
          </p>
        )}
        {children}
      </div>
    </header>
  );
}

export const pageStyles = stylex.create({
  main: {
    fontFamily: site.sans,
    backgroundColor: paintColor.paper,
    color: paintColor.ink,
    colorScheme: "light",
  },
  dark: {
    backgroundColor: paintColor.night,
    color: paintColor.cream,
    textAlign: "center",
    position: "relative",
  },
  top: {
    paddingTop: { default: "150px", "@media (max-width: 700px)": "120px" },
    paddingBottom: "84px",
    paddingInline: 0,
  },
  pixels: { paddingBottom: "calc(64px + 16vh)" },
  center: { display: "flex", flexDirection: "column", alignItems: "center" },
  blot: { marginTop: 0, marginInline: "auto", marginBottom: "22px" },
  display: {
    fontSize: "clamp(46px, 8vw, 118px)",
    fontWeight: 850,
    letterSpacing: "-0.052em",
    textWrap: "wrap",
  },
  accent: { color: paintColor.lavender },
  intro: {
    maxWidth: "640px",
    marginTop: "26px",
    marginInline: 0,
    marginBottom: 0,
    fontSize: "clamp(19px, 2vw, 26px)",
    lineHeight: 1.4,
    letterSpacing: "-0.02em",
    fontWeight: 550,
    color: paintColor.cream78,
    textWrap: "balance",
  },
  button: {
    position: "relative",
    isolation: "isolate",
    overflow: "hidden",
    boxSizing: "border-box",
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    height: "52px",
    paddingBlock: 0,
    paddingInline: "24px",
    fontFamily: site.sans,
    fontWeight: 650,
    fontSize: "15px",
    textDecoration: "none",
    textAlign: "center",
    borderRadius: "999px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: "transparent",
    color: { default: paintColor.cream, ":hover": paintColor.ink },
    outline: { default: null, ":focus-visible": `2px solid ${paintColor.copper}` },
    outlineOffset: "3px",
    transform: { default: null, ":hover": "translateY(-2px)", ":active": "scale(0.98)" },
    transition: { default: `transform .35s ${site.ease}, color .3s`, [media.reduced]: "none" },
    "::before": {
      content: "''",
      position: "absolute",
      inset: 0,
      borderRadius: "inherit",
      backgroundColor: paintColor.ink,
      zIndex: -2,
    },
    "::after": {
      content: "''",
      position: "absolute",
      inset: 0,
      borderRadius: "inherit",
      backgroundColor: paintColor.peach,
      zIndex: -1,
      transform: { default: "translateY(101%)", ":hover": "none" },
      transition: { default: `transform .5s ${site.ease}`, [media.reduced]: "none" },
    },
  },
  paperButton: {
    height: "56px",
    paddingInline: "28px",
    fontSize: "15.5px",
    color: paintColor.ink,
    "::before": { backgroundColor: paintColor.cream94 },
  },
});
