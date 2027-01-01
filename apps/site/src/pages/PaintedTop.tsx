import * as stylex from "@stylexjs/stylex";
import type { ReactNode } from "react";
import type { MascotPose } from "inkling-ui/mascot/player";
import { downloadColor as d, paintColor as c } from "../tokens.stylex.ts";
import { media, site } from "../landing/site.stylex.ts";
import { type } from "../landing/type.ts";
import { aspect, original, pictureSource } from "../media.ts";
import { LiveBlot, pose } from "./LiveBlot.tsx";
import { dissolve, pageStyles } from "./PageTop.tsx";

/**
 * The top of an inner page painted like the download page: one of the site's paintings under the
 * same indigo shade, the blot, a heavy title with its one italic word, and whatever the page puts
 * beneath. Its foot breaks into pixels over the paper that follows.
 */
export function PaintedTop({
  art,
  portrait = false,
  mood = pose.calm,
  title,
  accent,
  text,
  long = false,
  children,
}: {
  /** A painting under src/media/art, without the folder. */
  art: string;
  /** Whether siteMedia.ts cuts a tall crop of it, `art/<name>-portrait`. */
  portrait?: boolean;
  mood?: MascotPose;
  title: string;
  accent: string;
  text?: string;
  /** A title of more than a few words, set a size down so it keeps to three lines. */
  long?: boolean;
  children?: ReactNode;
}) {
  const name = `art/${art}`;
  return (
    <header
      {...dissolve}
      data-st-fill-color={c.paper}
      data-st-height="min(8svh, 92px)"
      {...stylex.props(pageStyles.dark, s.head)}
    >
      <div aria-hidden="true" {...stylex.props(s.art)}>
        <picture>
          {portrait ? (
            <source
              media="(max-aspect-ratio: 3/4)"
              {...pictureSource(`${name}-portrait`, "100vh")}
            />
          ) : (
            // Without a tall crop the painting covers a tall screen by its height, so it draws
            // as wide as that height times its shape.
            <source
              media="(max-aspect-ratio: 3/4)"
              {...pictureSource(name, `${Math.ceil(aspect(name) * 100)}vh`)}
            />
          )}
          <source media="(max-width: 1280px)" {...pictureSource(name, "100vw")} />
          <img src={original(name)} alt="" {...stylex.props(s.image)} />
        </picture>
      </div>
      <div {...stylex.props(s.intro)}>
        <LiveBlot pose={mood} size={132} follow style={[s.rise, s.blot]} />
        <h1 data-reveal-03="" {...stylex.props(type.display, s.title, long && s.long)}>
          {title} <em {...stylex.props(type.accent, s.accent)}>{accent}</em>
        </h1>
        {text && <p {...stylex.props(s.rise, s.text)}>{text}</p>}
        {children}
      </div>
    </header>
  );
}

const short = "@media (max-height: 760px)";
const rise = stylex.keyframes({ from: { opacity: 0, transform: "translateY(26px)" } });
const settle = stylex.keyframes({ from: { transform: "scale(1.06)" } });

const s = stylex.create({
  head: { position: "relative", isolation: "isolate" },
  art: {
    position: "absolute",
    inset: 0,
    zIndex: -1,
    overflow: "hidden",
    pointerEvents: "none",
    "::after": { content: "''", position: "absolute", inset: 0, backgroundImage: d.shade },
  },
  image: {
    position: "absolute",
    inset: 0,
    width: "100%",
    height: "100%",
    objectFit: "cover",
    animationName: { default: settle, [media.reduced]: "none" },
    animationDuration: "1.6s",
    animationTimingFunction: site.ease,
    animationFillMode: "both",
  },
  intro: {
    boxSizing: "border-box",
    display: "flex",
    flexDirection: "column",
    alignItems: "center",
    justifyContent: "center",
    minHeight: "min(100svh, 980px)",
    paddingTop: "max(110px, 13svh)",
    paddingBottom: "max(96px, 13svh)",
    paddingInline: "20px",
  },
  rise: {
    animationName: { default: rise, [media.reduced]: "none" },
    animationDuration: ".8s",
    animationTimingFunction: site.ease,
    animationFillMode: "both",
  },
  blot: {
    marginBottom: "clamp(10px, 1.8svh, 22px)",
    filter: `drop-shadow(0 12px 24px ${d.blotShadow})`,
    width: { default: "clamp(78px, 13svh, 132px)", [short]: "78px" },
    height: { default: "clamp(78px, 13svh, 132px)", [short]: "78px" },
  },
  title: {
    maxWidth: "15ch",
    fontSize: "min(11vw, 12.5svh, 112px)",
    fontWeight: 850,
    letterSpacing: "-0.054em",
    lineHeight: 1,
    textShadow: `0 8px 42px ${d.titleShadow}`,
  },
  long: { maxWidth: "13ch", fontSize: "min(9.4vw, 10svh, 92px)", lineHeight: 1.02 },
  accent: { color: c.peach },
  text: {
    maxWidth: "600px",
    marginTop: "clamp(18px, 2.6svh, 28px)",
    marginBottom: 0,
    marginInline: 0,
    fontSize: "clamp(17px, 1.7vw, 22px)",
    lineHeight: 1.45,
    letterSpacing: "-0.015em",
    fontWeight: 550,
    color: c.cream84,
    textShadow: `0 2px 14px ${d.metaShadow}`,
    textWrap: "balance",
    animationDelay: ".12s",
  },
});
