import * as stylex from "@stylexjs/stylex";
import { homeColor, paintColor } from "@inkling/ui/tokens.stylex";
import { useEffect, useRef, useState } from "react";
import { pixelBlock } from "./pixelSection.ts";
import { reveal, useReveal, useScrollProgress } from "./scrollMotion.ts";
import { media, site } from "./site.stylex.ts";
import { column, type } from "./type.ts";
import { shot, Window } from "./Window.tsx";
import { original, picture } from "../media.ts";

// The rows draw each thumbnail 44px square.
// All three are prints the deck at the top already loads, so the thumbnails reuse those copies.
const thumb = (name: string) => original(`things/${name}`);

type Kind = "image" | "pdf" | "screenshot";

const ARRIVALS: { title: string; kind: Kind; thumb: string }[] = [
  { title: "Arashiyama in full bloom", kind: "image", thumb: thumb("arashiyama") },
  { title: "Kansai rail pass: how to use", kind: "pdf", thumb: "" },
  { title: "Kiyomizu-dera, around 1890", kind: "image", thumb: thumb("kiyomizu") },
  { title: "Booking confirmed, 3 nights", kind: "screenshot", thumb: "" },
  {
    title: "Sudden shower over the bridge",
    kind: "image",
    thumb: thumb("sudden-shower"),
  },
];

export function Spaces({ intoDark = false }: { intoDark?: boolean }) {
  const [count, setCount] = useState(3);
  const [seen, setSeen] = useState(false);
  const list = useRef<HTMLOListElement>(null);
  const out = useRef<HTMLDivElement>(null);
  const stage = useScrollProgress<HTMLDivElement>(1);
  const [copy, shown] = useReveal<HTMLDivElement>();

  useEffect(() => {
    const element = list.current;
    if (!element) return;
    const watch = new IntersectionObserver(([entry]) => setSeen(Boolean(entry?.isIntersecting)));
    watch.observe(element);
    return () => watch.disconnect();
  }, []);

  useEffect(() => {
    if (!seen) return;
    // Fetch every thumbnail once the list is on screen, so none pops in after its row.
    for (const { thumb } of ARRIVALS) if (thumb) new Image().src = thumb;
  }, [seen]);

  useEffect(() => {
    if (!seen || window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const timer = window.setInterval(() => setCount((value) => value + 1), 2100);
    return () => clearInterval(timer);
  }, [seen]);

  useEffect(() => {
    if (!intoDark || !out.current) return;
    return pixelBlock(out.current);
  }, [intoDark]);

  // A fourth row stays one slot below the list while it fades out, so every row glides
  // down a slot on each arrival instead of the list jumping when the last one goes.
  const recent = [0, 1, 2, 3].map((back) => ({
    ...ARRIVALS[(count - back) % ARRIVALS.length]!,
    key: count - back,
    back,
  }));

  const section = (
    <section
      id="spaces"
      {...stylex.props(column.wrap, styles.section, intoDark && styles.sectionOut)}
    >
      <div ref={copy} {...stylex.props(reveal.hidden, shown && reveal.shown)}>
        <h2 {...stylex.props(type.display, styles.title)}>
          Spaces <em {...stylex.props(type.accent)}>fill themselves.</em>
        </h2>
        <p {...stylex.props(type.body, styles.lede)}>
          Save a search once and everything new that matches it shows up on its own. Prefer to pick?
          A regular Space holds exactly what you put in it.
        </p>
        <div {...stylex.props(styles.query)}>
          <span {...stylex.props(styles.queryLabel)}>Smart Space</span>
          <b {...stylex.props(styles.queryWord)}>kyoto</b>
        </div>
        <ol
          ref={list}
          aria-label="Things arriving in the Kyoto Space"
          {...stylex.props(styles.feed)}
        >
          {recent.map((item) => (
            <li
              key={item.key}
              aria-hidden={item.back === 3 || undefined}
              {...stylex.props(
                styles.row,
                styles.slot(item.back),
                item.back === 0 && styles.arriving,
                item.back === 1 && styles.older,
                item.back === 2 && styles.oldest,
                item.back === 3 && styles.leaving,
              )}
            >
              {item.thumb ? (
                <img
                  src={item.thumb}
                  loading="lazy"
                  width={44}
                  height={44}
                  alt=""
                  {...stylex.props(styles.icon)}
                />
              ) : (
                <i
                  {...stylex.props(
                    styles.icon,
                    item.kind === "screenshot" ? styles.drawnScreenshot : styles.drawnPdf,
                  )}
                />
              )}
              <span {...stylex.props(styles.rowText)}>
                <b {...stylex.props(styles.rowTitle)}>{item.title}</b>
                <small {...stylex.props(styles.rowKind)}>{item.kind} · added to kyoto</small>
              </span>
            </li>
          ))}
        </ol>
      </div>
      <div ref={stage} {...stylex.props(styles.stage)}>
        <img src={original("art/kyoto")} alt="" loading="lazy" {...stylex.props(styles.art)} />
        <div {...stylex.props(styles.shot)}>
          <Window>
            <img
              {...picture("app/kyotospace", "(max-width: 900px) calc(100vw + 110px), 830px")}
              width={2176}
              height={1360}
              alt="A Smart Space called Kyoto, gathering everything about the trip"
              loading="lazy"
              {...stylex.props(shot.image)}
            />
          </Window>
        </div>
      </div>
    </section>
  );
  if (!intoDark) return section;
  return (
    <div
      ref={out}
      data-st-03="22"
      data-st-mobile-resolution="10"
      data-st-fill-color={paintColor.night}
      data-st-height="30vh"
      {...stylex.props(styles.out)}
    >
      {section}
    </div>
  );
}

// Rows sit in fixed slots: 44px icon, 10px padding each side, 8px gap.
const ROW = 72;

const arrive = stylex.keyframes({
  from: { opacity: 0, transform: "translateY(-18px) scale(0.97)" },
});

const styles = stylex.create({
  section: {
    display: "grid",
    gridTemplateColumns: {
      default: "minmax(0, 5fr) minmax(0, 7fr)",
      [media.tablet]: "minmax(0, 1fr)",
    },
    gap: "48px",
    alignItems: "center",
    paddingBlock: "clamp(80px, 10vh, 130px)",
    scrollMarginTop: "20px",
  },
  sectionOut: { paddingBottom: 0 },
  out: { paddingBottom: "30vh" },
  title: { fontSize: "clamp(40px, 4.6vw, 66px)" },
  lede: { marginTop: "18px", fontSize: "17px", color: paintColor.ink64 },
  query: {
    display: "inline-flex",
    alignItems: "center",
    gap: "12px",
    marginTop: "28px",
    padding: "8px 8px 8px 16px",
    borderRadius: "99px",
    backgroundColor: paintColor.cream,
    boxShadow: `0 0 0 1px ${paintColor.ink12}`,
  },
  queryLabel: {
    fontFamily: site.mono,
    fontSize: "11px",
    letterSpacing: "0.1em",
    textTransform: "uppercase",
    color: paintColor.ink64,
  },
  queryWord: {
    padding: "6px 16px",
    borderRadius: "99px",
    backgroundColor: paintColor.ink,
    color: paintColor.cream,
    fontSize: "14px",
  },
  feed: {
    listStyle: "none",
    margin: "16px 0 0",
    padding: 0,
    position: "relative",
    height: `${ROW * 3}px`,
  },
  row: {
    position: "absolute",
    insetInline: 0,
    top: 0,
    transition: {
      default: `translate .7s ${site.ease},opacity .7s ${site.ease}`,
      [media.reduced]: "none",
    },
    display: "flex",
    alignItems: "center",
    gap: "12px",
    padding: "10px",
    borderRadius: "14px",
    backgroundColor: paintColor.cream,
    boxShadow: `0 10px 24px -18px ${paintColor.umber70}, 0 0 0 1px ${paintColor.ink12}`,
  },
  slot: (back: number) => ({ translate: `0 ${back * ROW}px` }),
  arriving: {
    animationName: arrive,
    animationDuration: "0.7s",
    animationTimingFunction: site.ease,
    animationFillMode: "both",
  },
  older: { opacity: 0.86 },
  oldest: { opacity: 0.68 },
  leaving: { opacity: 0, pointerEvents: "none" },
  icon: {
    display: "block",
    flex: "none",
    width: "44px",
    height: "44px",
    borderRadius: "9px",
    objectFit: "cover",
  },
  drawnPdf: {
    backgroundColor: paintColor.white,
    backgroundImage: `linear-gradient(${homeColor.pdfMark}, ${homeColor.pdfMark}), repeating-linear-gradient(transparent 0 5px, ${homeColor.pdfLines} 5px 7px)`,
    backgroundPosition: "28% 18%, 50% 100%",
    backgroundSize: "42% 13%, 64% 66%",
    backgroundRepeat: "no-repeat",
    boxShadow: `inset 0 0 0 1px ${paintColor.ink12}`,
  },
  drawnScreenshot: {
    backgroundColor: paintColor.white,
    backgroundImage: `linear-gradient(${homeColor.shotButton}, ${homeColor.shotButton}), linear-gradient(${homeColor.shotHeading}, ${homeColor.shotHeading}), linear-gradient(${homeColor.shotLines}, ${homeColor.shotLines}), linear-gradient(${homeColor.shotLines}, ${homeColor.shotLines})`,
    backgroundPosition: "50% 82%, 30% 20%, 40% 42%, 28% 58%",
    backgroundSize: "64% 14%, 56% 8%, 72% 6%, 52% 6%",
    backgroundRepeat: "no-repeat",
    boxShadow: `inset 0 0 0 1px ${paintColor.ink12}`,
  },
  rowText: { display: "grid", minWidth: 0 },
  rowTitle: {
    fontSize: "13.5px",
    whiteSpace: "nowrap",
    overflow: "hidden",
    textOverflow: "ellipsis",
  },
  rowKind: { fontFamily: site.mono, fontSize: "11px", color: paintColor.ink64 },
  stage: {
    position: "relative",
    isolation: "isolate",
    overflow: "hidden",
    height: { default: "640px", [media.tablet]: "380px" },
    borderRadius: { default: "28px", [media.tablet]: "22px" },
    "--p": "0",
  },
  art: {
    position: "absolute",
    inset: 0,
    zIndex: -1,
    display: "block",
    width: "100%",
    height: "100%",
    objectFit: "cover",
    transform: "scale(calc(1.18 - var(--p) * 0.14))",
  },
  shot: {
    position: "absolute",
    left: { default: "44px", [media.tablet]: "22px" },
    right: { default: "-190px", [media.tablet]: "-140px" },
    top: { default: "90px", [media.tablet]: "50px" },
    transform: "translateY(calc((1 - var(--p)) * 80px))",
  },
});
