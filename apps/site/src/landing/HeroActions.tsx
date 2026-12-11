import * as stylex from "@stylexjs/stylex";
import { paintColor as c } from "@inkling/ui/tokens.stylex";
import { useState } from "react";
import { usePlatform } from "../parts/platform.ts";
import { site, media } from "./site.stylex.ts";
import { base } from "./shared.ts";

export function HeroActions() {
  const platform = usePlatform();
  const label =
    platform === "darwin"
      ? "Mac"
      : platform === "win32"
        ? "Windows"
        : platform === "linux"
          ? "Linux"
          : null;
  const [hover, setHover] = useState(false);
  const [pull, setPull] = useState(false);
  return (
    <>
      <a
        href="/download"
        onPointerEnter={() => setHover(true)}
        onPointerLeave={() => setHover(false)}
        onFocus={() => setHover(true)}
        onBlur={() => setHover(false)}
        {...stylex.props(base.link, base.focus, s.link, s.primary, hover && s.lift)}
      >
        <span aria-hidden="true" {...stylex.props(s.fill, hover && s.filled)} />
        <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
          <path
            d="M8 1.5v9m0 0L4.2 6.8M8 10.5l3.8-3.7M2.5 14h11"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
        <span {...stylex.props(s.clip)}>
          <span {...stylex.props(s.label, hover && s.roll)}>
            Download {label ? `for ${label}` : "inkling"}
          </span>
        </span>
      </a>
      <a
        href="/#try"
        {...stylex.props(base.link, base.focus, s.link, s.try)}
        onPointerEnter={() => setPull(true)}
        onPointerLeave={() => setPull(false)}
        onFocus={() => setPull(true)}
        onBlur={() => setPull(false)}
      >
        <span {...stylex.props(s.paper)}>Try it in your browser</span>
        <span aria-hidden="true" {...stylex.props(s.neck, pull && s.break)} />
        <span {...stylex.props(s.arrow, pull && s.pull)}>
          <svg
            width="16"
            height="16"
            viewBox="0 0 16 16"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.8"
            aria-hidden="true"
          >
            <path d="M3 13 13 3M3 3h10v10" />
          </svg>
        </span>
      </a>
    </>
  );
}
const s = stylex.create({
  link: {
    display: "inline-flex",
    alignItems: "center",
    position: "relative",
    height: 56,
    whiteSpace: "nowrap",
    borderRadius: 999,
    fontWeight: 650,
    fontSize: 15.5,
    isolation: "isolate",
  },
  primary: {
    gap: 10,
    paddingInline: 29,
    overflow: "hidden",
    backgroundColor: c.ink,
    color: c.cream,
    boxShadow: `0 10px 30px -12px ${c.ink60}`,
    transitionProperty: "color,transform",
    transitionDuration: { default: ".35s", [media.reduced]: "0s" },
  },
  lift: { transform: "translateY(-2px)", color: c.ink },
  fill: {
    position: "absolute",
    inset: 0,
    zIndex: -1,
    backgroundColor: c.peach,
    borderRadius: 999,
    transform: "translateY(101%)",
    transitionProperty: "transform",
    transitionDuration: { default: ".5s", [media.reduced]: "0s" },
    transitionTimingFunction: site.ease,
  },
  filled: { transform: "none" },
  clip: { display: "inline-block", overflow: "hidden", lineHeight: 1.3 },
  label: {
    display: "block",
    textShadow: "0 -2em currentColor",
    transitionProperty: "transform",
    transitionTimingFunction: site.ease,
    transitionDuration: { default: ".3s", [media.reduced]: "0s" },
  },
  roll: { transform: "translateY(2em)" },
  try: { filter: `drop-shadow(0 12px 16px ${c.shadow30})`, color: c.ink, fontSize: 15 },
  paper: {
    display: "flex",
    alignItems: "center",
    height: "100%",
    paddingInline: 30,
    borderRadius: 999,
    backgroundColor: c.cream,
  },
  neck: {
    position: "absolute",
    right: 28,
    width: 51,
    height: 56,
    zIndex: -1,
    transitionTimingFunction: site.ease,
    backgroundColor: c.cream,
    transitionProperty: "transform",
    transitionDuration: { default: ".26s", [media.reduced]: "0s" },
  },
  break: { transform: "scaleY(0)" },
  arrow: {
    marginLeft: -5,
    backgroundColor: c.cream,
    width: 56,
    height: 56,
    display: "grid",
    placeItems: "center",
    borderRadius: "50%",
    transitionProperty: "transform",
    transitionDuration: { default: ".88s", [media.reduced]: "0s" },
    transitionTimingFunction: "cubic-bezier(.14,.9,.16,1)",
  },
  pull: { transform: "translateX(16px) rotate(45deg)" },
});
