import * as stylex from "@stylexjs/stylex";
import { paintColor as c } from "../tokens.stylex.ts";
import { DownloadIcon, Icon } from "inkling-ui/icons";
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
        <Icon icon={DownloadIcon} size={16} strokeWidth={2.7} aria-hidden="true" />
        <span {...stylex.props(s.clip)}>
          <span {...stylex.props(s.label, hover && s.roll)}>
            Download {label ? `for ${label}` : "inkling"}
          </span>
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
});
