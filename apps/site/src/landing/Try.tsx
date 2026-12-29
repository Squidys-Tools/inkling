import * as stylex from "@stylexjs/stylex";
import { paintColor } from "../tokens.stylex.ts";
import { ArrowUpRightIcon, Icon } from "inkling-ui/icons";
import { reveal, useReveal } from "./scrollMotion.ts";
import { media } from "./site.stylex.ts";
import { column, type } from "./type.ts";
import { Window } from "./Window.tsx";
import { demo } from "../layout/links.ts";
import { original } from "../media.ts";
import { RuneDemoIsland } from "../demo/RuneDemoIsland.tsx";

export function Try() {
  const [head, shown] = useReveal<HTMLDivElement>();
  return (
    <section id="try" {...stylex.props(styles.section)}>
      <div
        ref={head}
        {...stylex.props(column.wrap, styles.head, reveal.hidden, shown && reveal.shown)}
      >
        <h2 {...stylex.props(type.display)}>
          Try the <em {...stylex.props(type.accent)}>real thing.</em>
        </h2>
        <p {...stylex.props(type.body, styles.lede)}>
          Try inkling right here with a sample library. Search, browse Piles and Trails, open cards,
          or add your own notes.
        </p>
      </div>
      <div {...stylex.props(column.wrap, styles.stage)}>
        <img src={original("art/flowers")} alt="" loading="lazy" {...stylex.props(styles.art)} />
        <Window>
          <RuneDemoIsland />
        </Window>
      </div>
      <p {...stylex.props(column.wrap, styles.links)}>
        <a href={demo} {...stylex.props(styles.link)}>
          <span>Open it full screen</span>
          <Icon icon={ArrowUpRightIcon} size={14} strokeWidth={2.4} aria-hidden="true" />
        </a>
      </p>
    </section>
  );
}

const styles = stylex.create({
  section: {
    backgroundColor: paintColor.night,
    color: paintColor.cream,
    paddingTop: "clamp(48px, 7vh, 90px)",
    paddingBottom: "clamp(70px, 9vh, 110px)",
  },
  head: { display: "grid", justifyItems: "center", gap: "16px", textAlign: "center" },
  lede: { maxWidth: "560px", fontSize: "18px", color: paintColor.cream72 },
  stage: {
    boxSizing: "border-box",
    position: "relative",
    isolation: "isolate",
    overflow: "hidden",
    marginTop: "48px",
    padding: { default: "clamp(24px, 4.5vw, 56px)", [media.compact]: "10px" },
    borderRadius: { default: "28px", [media.compact]: "20px" },
  },
  art: {
    position: "absolute",
    inset: 0,
    width: "100%",
    height: "100%",
    objectFit: "cover",
    zIndex: -1,
    opacity: 0.45,
    pointerEvents: "none",
  },
  links: {
    display: "flex",
    justifyContent: "center",
    marginTop: "24px",
  },
  link: {
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    color: paintColor.cream72,
    textDecoration: "none",
    fontSize: "14px",
    fontWeight: 550,
  },
});
