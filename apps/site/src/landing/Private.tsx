import * as stylex from "@stylexjs/stylex";
import { paintColor } from "@inkling/ui/tokens.stylex";
import { useEffect, useRef } from "react";
import { LiveBlot, pose } from "../pages/LiveBlot.tsx";
import { pixelBlock } from "./pixelSection.ts";
import { reveal, useReveal } from "./scrollMotion.ts";
import { media } from "./site.stylex.ts";
import { column, type } from "./type.ts";

const FACTS = [
  {
    title: "A file and a folder.",
    text: "Your library is a SQLite file and a folder of your files, on your own disk. Export both together.",
  },
  {
    title: "No account. No feed.",
    text: "Nothing to sign up for, nothing social, no analytics.",
  },
  {
    title: "Works offline.",
    text: "It goes online only to fetch links you save, play videos and X posts you open, and check GitHub for updates on Windows and Linux.",
  },
];

function Fact({ title, text, order }: { title: string; text: string; order: number }) {
  const [ref, shown] = useReveal<HTMLElement>();
  return (
    <article
      ref={ref}
      {...stylex.props(
        styles.fact,
        reveal.hidden,
        reveal.delay(order * 0.1),
        shown && reveal.shown,
      )}
    >
      <h3 {...stylex.props(type.title, styles.factTitle)}>{title}</h3>
      <p {...stylex.props(type.body, styles.factText)}>{text}</p>
    </article>
  );
}

export function Private() {
  const section = useRef<HTMLElement>(null);
  const [head, shown] = useReveal<HTMLDivElement>();

  useEffect(() => {
    if (!section.current) return;
    return pixelBlock(section.current);
  }, []);

  return (
    <section
      ref={section}
      id="private"
      data-st-03="22"
      data-st-mobile-resolution="10"
      data-st-fill-color={paintColor.paper}
      data-st-height="min(12svh, 116px)"
      data-st-start="bottom 75%"
      {...stylex.props(styles.section)}
    >
      <div {...stylex.props(column.wrap)}>
        <div ref={head} {...stylex.props(styles.head, reveal.hidden, shown && reveal.shown)}>
          <LiveBlot pose={pose.calm} size={132} follow playful />
          <h2 {...stylex.props(type.display)}>
            Yours. <em {...stylex.props(type.accent, styles.accent)}>On your disk.</em>
          </h2>
        </div>
        <div {...stylex.props(styles.facts)}>
          {FACTS.map((fact, order) => (
            <Fact key={fact.title} title={fact.title} text={fact.text} order={order} />
          ))}
        </div>
      </div>
    </section>
  );
}

const styles = stylex.create({
  section: {
    backgroundColor: paintColor.night,
    color: paintColor.cream,
    paddingTop: "clamp(80px, 11vh, 140px)",
    paddingBottom: "calc(46px + min(12svh, 116px))",
    scrollMarginTop: 0,
  },
  head: { display: "grid", justifyItems: "center", gap: "26px", textAlign: "center" },
  accent: { color: paintColor.lavender },
  facts: {
    display: "grid",
    gridTemplateColumns: {
      default: "repeat(3, minmax(0, 1fr))",
      [media.tablet]: "minmax(0, 1fr)",
    },
    gap: "18px",
    marginTop: { default: "72px", [media.tablet]: "44px" },
  },
  fact: {
    padding: "30px",
    borderRadius: "22px",
    backgroundColor: paintColor.cream05,
    boxShadow: `inset 0 0 0 1px ${paintColor.cream10}`,
  },
  factTitle: { fontSize: "25px" },
  factText: { marginTop: "12px", fontSize: "15px", color: paintColor.cream84 },
});
