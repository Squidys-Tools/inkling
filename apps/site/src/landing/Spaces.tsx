import * as stylex from "@stylexjs/stylex";
import { homeColor, paintColor } from "@inkling/ui/tokens.stylex";
import { useEffect, useRef, useState } from "react";
import { pixelBlock } from "./pixelSection.ts";
import { reveal, useReveal, useScrollProgress } from "./scrollMotion.ts";
import { media, site } from "./site.stylex.ts";
import { column, type } from "./type.ts";
import { shot, Window } from "./Window.tsx";

type Kind = "image" | "pdf" | "screenshot";

const ARRIVALS: { title: string; kind: Kind; thumb: string }[] = [
  { title: "Arashiyama in full bloom", kind: "image", thumb: "/media/things/arashiyama.webp" },
  { title: "Kansai rail pass: how to use", kind: "pdf", thumb: "" },
  { title: "Kiyomizu-dera, around 1890", kind: "image", thumb: "/media/things/kiyomizu.webp" },
  { title: "Booking confirmed, 3 nights", kind: "screenshot", thumb: "" },
  {
    title: "Sudden shower over the bridge",
    kind: "image",
    thumb: "/media/things/sudden-shower.webp",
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
    if (!seen || window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const timer = window.setInterval(() => setCount((value) => value + 1), 2100);
    return () => clearInterval(timer);
  }, [seen]);

  useEffect(() => {
    if (!intoDark || !out.current) return;
    return pixelBlock(out.current);
  }, [intoDark]);

  const recent = [0, 1, 2].map((back) => ({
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
              {...stylex.props(
                styles.row,
                item.back === 0 && styles.arriving,
                item.back === 1 && styles.older,
                item.back === 2 && styles.oldest,
              )}
            >
              {item.thumb ? (
                <img
                  src={item.thumb}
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
        <img src="/media/art/kyoto.webp" alt="" loading="lazy" {...stylex.props(styles.art)} />
        <div {...stylex.props(styles.shot)}>
          <Window>
            <img
              src="/media/app/kyotospace.webp"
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

const arrive = stylex.keyframes({
  from: { opacity: 0, transform: "translateX(46px) scale(0.96)" },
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
    display: "grid",
    gap: "8px",
    minHeight: "216px",
    alignContent: "start",
  },
  row: {
    display: "flex",
    alignItems: "center",
    gap: "12px",
    padding: "10px",
    borderRadius: "14px",
    backgroundColor: paintColor.cream,
    boxShadow: `0 10px 24px -18px ${paintColor.umber70}, 0 0 0 1px ${paintColor.ink12}`,
  },
  arriving: {
    animationName: arrive,
    animationDuration: "0.65s",
    animationTimingFunction: site.ease,
    animationFillMode: "both",
  },
  older: { opacity: 0.86 },
  oldest: { opacity: 0.68 },
  icon: {
    display: "block",
    flex: "none",
    width: "44px",
    height: "44px",
    borderRadius: "9px",
    objectFit: "cover",
  },
  drawnPdf: {
    background: `linear-gradient(${homeColor.pdfMark}, ${homeColor.pdfMark}) 28% 18% / 42% 13% no-repeat, repeating-linear-gradient(transparent 0 5px, ${homeColor.pdfLines} 5px 7px) 50% 100% / 64% 66% no-repeat, ${paintColor.white}`,
    boxShadow: `inset 0 0 0 1px ${paintColor.ink12}`,
  },
  drawnScreenshot: {
    background: `linear-gradient(${homeColor.shotButton}, ${homeColor.shotButton}) 50% 82% / 64% 14% no-repeat, linear-gradient(${homeColor.shotHeading}, ${homeColor.shotHeading}) 30% 20% / 56% 8% no-repeat, linear-gradient(${homeColor.shotLines}, ${homeColor.shotLines}) 40% 42% / 72% 6% no-repeat, linear-gradient(${homeColor.shotLines}, ${homeColor.shotLines}) 28% 58% / 52% 6% no-repeat, ${paintColor.white}`,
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
