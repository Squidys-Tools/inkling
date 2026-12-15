import * as stylex from "@stylexjs/stylex";
import { homeColor, paintColor } from "@inkling/ui/tokens.stylex";
import { useEffect, useRef, useState } from "react";
import { playDemo } from "./demoTour.ts";
import { reveal, useReveal } from "./scrollMotion.ts";
import { media, site } from "./site.stylex.ts";
import { column, type } from "./type.ts";
import { Window } from "./Window.tsx";
import { demo } from "../layout/links.ts";
import { original } from "../media.ts";

const IDLE_MS = 5000;

export function Try() {
  const stage = useRef<HTMLDivElement>(null);
  const frame = useRef<HTMLIFrameElement>(null);
  const [near, setNear] = useState(false);
  const [seen, setSeen] = useState(false);
  const [ready, setReady] = useState(false);
  const [held, setHeld] = useState(false);
  const [taken, setTaken] = useState(false);
  const [head, shown] = useReveal<HTMLDivElement>();

  useEffect(() => {
    const element = stage.current;
    if (!element) return;
    const loadSoon = new IntersectionObserver(
      ([entry]) => {
        if (entry?.isIntersecting) setNear(true);
      },
      { rootMargin: "1200px 0px" },
    );
    // Once it has scrolled away the page gets its scrolling back.
    const inView = new IntersectionObserver(
      ([entry]) => {
        if (!entry) return;
        setSeen(entry.intersectionRatio >= 0.45);
        if (entry.isIntersecting) return;
        setHeld(false);
        setTaken(false);
      },
      { threshold: [0, 0.45] },
    );
    loadSoon.observe(element);
    inView.observe(element);
    return () => {
      loadSoon.disconnect();
      inView.disconnect();
    };
  }, []);

  // Someone who takes over and then leaves it alone for a few seconds hands it back.
  useEffect(() => {
    const doc = frame.current?.contentDocument;
    if (!held || !doc) return;
    let idle = 0;
    const wait = () => {
      window.clearTimeout(idle);
      idle = window.setTimeout(() => {
        setHeld(false);
        setTaken(false);
      }, IDLE_MS);
    };
    const events = new AbortController();
    for (const name of ["pointermove", "pointerdown", "keydown", "wheel", "input"])
      doc.addEventListener(name, wait, { capture: true, passive: true, signal: events.signal });
    wait();
    return () => {
      window.clearTimeout(idle);
      events.abort();
    };
  }, [held]);

  useEffect(() => {
    if (!ready || !seen || taken || !frame.current) return;
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    return playDemo(frame.current);
  }, [ready, seen, taken]);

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
          This is inkling itself, running right here with a sample library. Watch it for a bit, or
          take over.
        </p>
      </div>
      <div ref={stage} {...stylex.props(column.wrap, styles.stage)}>
        <img src={original("art/flowers")} alt="" loading="lazy" {...stylex.props(styles.art)} />
        <Window title="inkling · sample library">
          <div {...stylex.props(styles.live)}>
            {near && (
              // oxlint-disable-next-line react/iframe-missing-sandbox -- the tour drives this same-origin demo, which needs scripts and its own origin; a sandbox would void both.
              <iframe
                ref={frame}
                src={demo}
                title="inkling, running in your browser"
                // The app paints a moment after its document loads.
                onLoad={() => window.setTimeout(() => setReady(true), 1200)}
                {...stylex.props(styles.frame)}
              />
            )}
            {!held && (
              <button
                type="button"
                onClick={() => {
                  setHeld(true);
                  setTaken(true);
                }}
                {...stylex.props(stylex.defaultMarker(), styles.shield)}
              >
                <span {...stylex.props(styles.badge)}>
                  <i aria-hidden="true" {...stylex.props(styles.dot)} />
                  {taken ? "Click to use it" : "Playing by itself · click to take over"}
                </span>
              </button>
            )}
          </div>
        </Window>
      </div>
      <p {...stylex.props(column.wrap, styles.links)}>
        <a href={demo} target="_blank" rel="noreferrer" {...stylex.props(styles.link)}>
          Open it full screen ↗
        </a>
      </p>
    </section>
  );
}

const beat = stylex.keyframes({
  "50%": { opacity: 0.3, transform: "scale(0.7)" },
});

const styles = stylex.create({
  section: {
    backgroundColor: paintColor.night,
    color: paintColor.cream,
    paddingTop: "clamp(48px, 7vh, 90px)",
    paddingBottom: "clamp(70px, 9vh, 110px)",
  },
  head: { display: "grid", justifyItems: "center", gap: "16px", textAlign: "center" },
  lede: { maxWidth: "540px", fontSize: "18px", color: paintColor.cream72 },
  stage: {
    boxSizing: "border-box",
    position: "relative",
    isolation: "isolate",
    overflow: "hidden",
    marginTop: "48px",
    padding: { default: "clamp(24px, 4.5vw, 72px)", [media.compact]: "10px" },
    borderRadius: { default: "28px", [media.compact]: "20px" },
  },
  art: {
    position: "absolute",
    inset: 0,
    zIndex: -1,
    display: "block",
    width: "100%",
    height: "100%",
    objectFit: "cover",
    objectPosition: "50% 60%",
  },
  live: {
    position: "relative",
    height: { default: "min(740px, 78svh)", [media.compact]: "72svh" },
    backgroundColor: paintColor.frame,
  },
  frame: { display: "block", width: "100%", height: "100%", borderWidth: 0 },
  shield: {
    position: "absolute",
    inset: 0,
    display: "flex",
    alignItems: "flex-end",
    justifyContent: "center",
    padding: "0 12px 22px",
    borderWidth: 0,
    backgroundColor: "transparent",
    cursor: "pointer",
  },
  badge: {
    display: "inline-flex",
    alignItems: "center",
    gap: "10px",
    padding: { default: "12px 20px", [media.compact]: "10px 15px" },
    borderRadius: "99px",
    backgroundColor: paintColor.cream,
    color: paintColor.ink,
    fontFamily: site.sans,
    fontSize: { default: "14px", [media.compact]: "12.5px" },
    fontWeight: 650,
    boxShadow: `0 18px 40px -12px ${paintColor.black80}`,
    transform: { default: "none", [stylex.when.ancestor(":hover")]: "translateY(-3px)" },
    transitionProperty: "transform",
    transitionDuration: "0.35s",
    transitionTimingFunction: site.ease,
  },
  dot: {
    width: "8px",
    height: "8px",
    borderRadius: "50%",
    backgroundColor: homeColor.live,
    animationName: { default: beat, [media.reduced]: "none" },
    animationDuration: "1.4s",
    animationTimingFunction: "ease-in-out",
    animationIterationCount: "infinite",
  },
  links: { marginTop: "18px", textAlign: "center", fontSize: "15px", fontWeight: 550 },
  link: { color: paintColor.cream72, textUnderlineOffset: "4px" },
});
