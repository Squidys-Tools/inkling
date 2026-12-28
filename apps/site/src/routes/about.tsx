import * as stylex from "@stylexjs/stylex";
import { paintColor } from "../tokens.stylex.ts";
import { createFileRoute } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import { media, site } from "../landing/site.stylex.ts";
import { column, type } from "../landing/type.ts";
import { seo } from "../layout/seo.ts";
import { LiveBlot, pose } from "../pages/LiveBlot.tsx";
import { pageStyles } from "../pages/PageTop.tsx";
import { useTextReveal } from "../pages/motion.ts";

export const Route = createFileRoute("/about")({
  head: () =>
    seo({
      title: "Meet the blot · inkling",
      description: "Meet the little ink blot that lives in inkling.",
      path: "/about",
    }),
  component: About,
});

const moods = [
  { name: "Resting", text: "Drifts and blinks in the sidebar.", pose: pose.calm },
  { name: "Listening", text: "Perks up when you click the search box.", pose: pose.attentive },
  { name: "Curious", text: "Leans in once you start typing.", pose: pose.curious },
  { name: "Working", text: "A blue dot while something saves.", pose: pose.busy },
  { name: "Sad", text: "Looks down when a save fails.", pose: pose.sad },
];

function About() {
  const [pick, setPick] = useState(moods[0]);
  const [poked, setPoked] = useState(false);
  const ref = useRef<HTMLElement>(null);
  useTextReveal(ref);
  useEffect(() => {
    if (!poked) return;
    const timer = window.setTimeout(() => setPoked(false), 1300);
    return () => window.clearTimeout(timer);
  }, [poked]);
  return (
    <main
      id="main"
      tabIndex={-1}
      ref={ref}
      {...stylex.props(pageStyles.main, pageStyles.dark, styles.meet)}
    >
      <div {...stylex.props(column.wrap, pageStyles.center)}>
        <h1 data-reveal-03="" {...stylex.props(type.display, pageStyles.display)}>
          Meet <em {...stylex.props(type.accent, pageStyles.accent)}>the blob.</em>
        </h1>
        <p
          data-reveal-03=""
          data-delay="0.4"
          data-stagger="0.018"
          {...stylex.props(pageStyles.intro)}
        >
          A small ink blot lives in inkling. It never talks. It is also the app icon.
        </p>
        <button
          type="button"
          aria-label="Poke the blot"
          onClick={() => setPoked(true)}
          {...stylex.props(styles.stage)}
        >
          <LiveBlot
            pose={poked ? pose.wink : pick.pose}
            size={340}
            phoneSize={240}
            follow
            style={styles.figure}
          />
          <span {...stylex.props(styles.hint)}>{poked ? "Hi" : "Poke it"}</span>
        </button>
        <div role="group" aria-label="Moods" {...stylex.props(styles.moods)}>
          {moods.map((mood) => (
            <button
              key={mood.name}
              type="button"
              aria-pressed={mood === pick}
              onClick={() => {
                setPoked(false);
                setPick(mood);
              }}
              {...stylex.props(styles.mood, mood === pick && styles.active)}
            >
              <LiveBlot pose={mood.pose} size={92} />
              <b {...stylex.props(styles.name)}>{mood.name}</b>
              <span {...stylex.props(styles.description)}>{mood.text}</span>
            </button>
          ))}
        </div>
      </div>
    </main>
  );
}

const narrow = "@media (max-width: 700px)";
const styles = stylex.create({
  meet: {
    boxSizing: "border-box",
    minHeight: "max(100svh, 760px)",
    padding: { default: "150px 0 96px", [narrow]: "120px 0 96px" },
    overflow: "clip",
  },
  stage: {
    position: "relative",
    display: "grid",
    placeItems: "center",
    margin: "34px 0 22px",
    padding: 0,
    borderWidth: 0,
    borderRadius: "50%",
    backgroundColor: "transparent",
    color: "inherit",
    cursor: "pointer",
    outline: { default: null, ":focus-visible": `2px solid ${paintColor.lavender}` },
    outlineOffset: "10px",
    "::before": {
      content: "''",
      position: "absolute",
      inset: "4% -14%",
      borderRadius: "50%",
      backgroundImage: `radial-gradient(closest-side, ${paintColor.lavender24}, transparent 72%)`,
      filter: "blur(8px)",
    },
  },
  figure: { position: "relative" },
  hint: {
    position: "absolute",
    bottom: "-8px",
    fontFamily: site.mono,
    fontSize: "12px",
    fontWeight: 500,
    letterSpacing: "0.14em",
    textTransform: "uppercase",
    color: paintColor.cream50,
  },
  moods: {
    display: "grid",
    gridTemplateColumns: {
      default: "repeat(5,minmax(0,1fr))",
      "@media (max-width: 1000px)": "repeat(3,minmax(0,1fr))",
      [narrow]: "repeat(2,minmax(0,1fr))",
    },
    gap: { default: "14px", [narrow]: "10px" },
    width: "100%",
    marginTop: "46px",
  },
  mood: {
    display: "flex",
    flexDirection: "column",
    alignItems: "center",
    gap: "6px",
    padding: "18px 14px 22px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: paintColor.cream12,
    borderRadius: "22px",
    fontFamily: "inherit",
    color: "inherit",
    cursor: "pointer",
    backgroundColor: { default: paintColor.cream03, ":hover": paintColor.cream07 },
    transform: { default: null, ":hover": "translateY(-4px)", [media.reduced]: "none" },
    transition: {
      default: `transform .45s ${site.ease}, background-color .35s, border-color .35s`,
      [media.reduced]: "none",
    },
    gridColumn: { default: null, [narrow]: { default: null, ":last-child": "1 / -1" } },
  },
  active: { borderColor: paintColor.lavender, backgroundColor: paintColor.lavender13 },
  name: { marginTop: "4px", fontSize: "17px", fontWeight: 750, letterSpacing: "-0.02em" },
  description: { fontSize: "13.5px", lineHeight: 1.4, color: paintColor.cream62 },
});
