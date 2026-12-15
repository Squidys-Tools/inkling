import * as stylex from "@stylexjs/stylex";
import { paintColor, siteCardColor, flyColor } from "@inkling/ui/tokens.stylex";
import { useEffect, useRef } from "react";
import { site, media } from "./site.stylex.ts";
import { base } from "./shared.ts";
import { flyScroll } from "./flyScroll.ts";
import { useMediaQuery } from "./environment.ts";
import { original } from "../media.ts";

const items = [
  { image: "great-wave" },
  {
    quote: "It is not that we have a short time to live, but that we waste a lot of it.",
    by: "Seneca",
    tall: true,
  },
  { image: "earthrise", tall: true },
  { note: "A weekend by the water" },
  { image: "sudden-shower", tall: true },
  { pdf: "Kansai rail pass: how to use" },
  { image: "apollo-11-launch", tall: true },
  { image: "kiyomizu" },
  { quote: "I went to the woods because I wished to live deliberately.", by: "Thoreau" },
  { image: "wheat-field" },
  { image: "aurora-iss" },
  { image: "arashiyama" },
];
function Card({ item }: { item: (typeof items)[number] }) {
  if (item.image)
    return (
      <img
        src={original(`things/${item.image}`)}
        alt=""
        loading="lazy"
        {...stylex.props(base.picture, s.image)}
      />
    );
  return (
    <div {...stylex.props(s.saved, !!item.quote && s.quote, !!item.pdf && s.pdf)}>
      <span {...stylex.props(s.kind)}>
        {item.quote ? "quote" : item.pdf ? "pdf · 4 pages" : "note"}
      </span>
      {item.quote ? (
        <>
          <blockquote {...stylex.props(s.text)}>“{item.quote}”</blockquote>
          <span {...stylex.props(s.by)}>{item.by}</span>
        </>
      ) : (
        <>
          <b {...stylex.props(s.title)}>{item.note ?? item.pdf}</b>
          {item.note ? (
            <p {...stylex.props(base.flush, s.note)}>
              Bring a notebook, a camera and a warm layer. Leave room for the unplanned.
            </p>
          ) : (
            <i {...stylex.props(s.rules)} />
          )}
        </>
      )}
    </div>
  );
}
export function Fly() {
  const root = useRef<HTMLElement>(null);
  const reduced = useMediaQuery("(prefers-reduced-motion: reduce)");
  useEffect(() => {
    if (root.current && !reduced && !matchMedia("(prefers-reduced-motion: reduce)").matches)
      return flyScroll(root.current);
  }, [reduced]);
  return (
    <section data-flying-media="" aria-labelledby="fly-title" ref={root} {...stylex.props(s.fly)}>
      <div {...stylex.props(s.camera)}>
        <div {...stylex.props(s.heading)}>
          <h2 id="fly-title" {...stylex.props(base.flush, s.h2)}>
            <span {...stylex.props(s.line)}>
              <span data-line="" {...stylex.props(s.block)}>
                You saved it.
              </span>
            </span>
            <span {...stylex.props(s.line)}>
              <span data-line="" {...stylex.props(s.block)}>
                <em {...stylex.props(s.em)}>Somewhere.</em>
              </span>
            </span>
          </h2>
        </div>
        <div aria-hidden="true" {...stylex.props(s.media)}>
          {items.map((item, i) => (
            <div
              key={item.image ?? item.by ?? item.pdf ?? item.note}
              data-panel=""
              {...stylex.props(s.panel, item.tall && s.tall, places[i % 6])}
            >
              <Card item={item} />
            </div>
          ))}
        </div>
      </div>
    </section>
  );
}
const small = "@media (max-width: 480px) and (prefers-reduced-motion: no-preference)";
const titleSize = "clamp(48px,8vw,122px)";
// The clearing behind the title, sized to the title so it never washes out a picture.
const clearing = `ellipse calc(4.2 * ${titleSize}) calc(2.1 * ${titleSize}) at 50% 50%`;
const motion = "@media (min-width: 481px) and (prefers-reduced-motion: no-preference)";
const s = stylex.create({
  fly: {
    "--fly-unit": {
      default: "calc(100vw / 1440)",
      "@media (max-width: 480px)": "calc(100vw / 375)",
    },
    position: "relative",
    backgroundColor: paintColor.paper,
    color: paintColor.ink,
    height: {
      default: "420svh",
      "@media (max-width: 600px) and (prefers-reduced-motion: no-preference)": "300svh",
      [media.reduced]: "auto",
    },
    padding: { default: 0, [media.reduced]: "100px 20px" },
  },
  camera: {
    position: { default: "sticky", [media.reduced]: "static" },
    top: 0,
    width: "100%",
    height: { default: "100svh", [media.reduced]: "auto" },
    overflow: { default: "clip", [media.reduced]: "visible" },
  },
  heading: {
    position: "relative",
    zIndex: 1,
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    height: { default: "100%", [media.reduced]: "auto" },
    marginBottom: { default: 0, [media.reduced]: "48px" },
    pointerEvents: "none",
  },
  h2: {
    fontSize: titleSize,
    fontWeight: 800,
    lineHeight: 0.96,
    letterSpacing: "-0.05em",
    textAlign: "center",
    textWrap: "balance",
  },
  em: { fontFamily: site.serif, fontStyle: "italic", fontWeight: 500, letterSpacing: "-0.02em" },
  line: { display: "block", overflow: "clip", paddingBottom: "0.08em" },
  block: { display: "block" },
  media: {
    position: { default: "absolute", [media.reduced]: "static" },
    inset: 0,
    perspective: "100vw",
    pointerEvents: "none",
    zIndex: 0,
    display: { default: "block", [media.reduced]: "grid" },
    gridTemplateColumns: "repeat(auto-fill,minmax(min(240px,44%),1fr))",
    alignItems: "start",
    gap: "16px",
    maxWidth: { default: "none", [media.reduced]: "1180px" },
    marginInline: "auto",
    "::after": {
      content: '""',
      position: "absolute",
      inset: 0,
      display: { default: "block", [media.reduced]: "none" },
      backgroundImage: `radial-gradient(${clearing},${paintColor.paper} 0 55%,${paintColor.paper86} 76%,${flyColor.paperClear} 100%)`,
    },
  },
  panel: {
    containerType: "inline-size",
    position: { default: "absolute", [media.reduced]: "relative" },
    width: {
      default: "calc(350 * var(--fly-unit))",
      "@media (max-width: 600px) and (prefers-reduced-motion: no-preference)":
        "calc(160 * var(--fly-unit))",
      [media.reduced]: "100%",
    },
    aspectRatio: "1792 / 1200",
    backgroundColor: paintColor.cream,
    overflow: "hidden",
    borderRadius: "calc(14 * var(--fly-unit))",
    boxShadow: `0 30px 60px -28px ${flyColor.shadow}, 0 0 0 1px ${paintColor.ink12}`,
    opacity: { default: 0, [media.reduced]: 1 },
    transform: { default: "translateZ(-200vw)", [media.reduced]: "none" },
  },
  tall: { aspectRatio: "1792 / 2036" },
  a: {
    top: { default: "auto", [motion]: "calc(82 * var(--fly-unit))", [small]: "12%" },
    left: { default: "auto", [motion]: "calc(24 * var(--fly-unit))", [small]: "4%" },
  },
  b: {
    top: { default: "auto", [motion]: "calc(82 * var(--fly-unit))", [small]: "24%" },
    right: { default: "auto", [motion]: "calc(24 * var(--fly-unit))", [small]: "4%" },
  },
  c: {
    bottom: { default: "auto", [motion]: "calc(24 * var(--fly-unit))", [small]: "12%" },
    right: {
      default: "auto",
      "@media (min-width: 481px) and (prefers-reduced-motion: no-preference)":
        "calc(166 * var(--fly-unit))",
    },
    left: { default: "auto", [small]: "6%" },
  },
  d: {
    top: { default: "auto", [motion]: "calc(82 * var(--fly-unit))", [small]: "10%" },
    left: { default: "auto", [motion]: "calc(140 * var(--fly-unit))", [small]: "52%" },
  },
  e: {
    bottom: { default: "auto", [motion]: "calc(24 * var(--fly-unit))", [small]: "8%" },
    left: { default: "auto", [motion]: "calc(580 * var(--fly-unit))", [small]: "52%" },
  },
  f: {
    top: { default: "auto", [motion]: "calc(80 * var(--fly-unit))", [small]: "62%" },
    right: { default: "auto", [motion]: "calc(120 * var(--fly-unit))", [small]: "4%" },
  },
  image: { position: "absolute", inset: 0, width: "100%", height: "100%", objectFit: "cover" },
  saved: {
    position: "absolute",
    inset: 0,
    display: "flex",
    flexDirection: "column",
    gap: "4cqw",
    padding: "8cqw",
    backgroundColor: paintColor.cream,
  },
  kind: {
    fontFamily: site.mono,
    fontSize: "3.8cqw",
    fontWeight: 400,
    letterSpacing: "0.1em",
    textTransform: "uppercase",
    color: paintColor.ink64,
  },
  title: { fontSize: "8cqw", lineHeight: 1.15, letterSpacing: "-0.03em" },
  note: { fontSize: "5cqw", lineHeight: 1.55, textWrap: "pretty", color: paintColor.ink64 },
  text: {
    margin: "auto 0",
    fontStyle: "italic",
    fontWeight: 500,
    fontSize: "8.4cqw",
    lineHeight: 1.3,
    fontFamily: site.serif,
  },
  by: { fontSize: "4.6cqw", color: paintColor.ink64 },
  quote: { backgroundColor: siteCardColor.quote },
  pdf: { backgroundColor: siteCardColor.pdf },
  rules: {
    marginTop: "auto",
    height: "16cqw",
    backgroundImage: `repeating-linear-gradient(${paintColor.ink12} 0 1.4cqw, transparent 1.4cqw 5cqw)`,
  },
});
const places = [s.a, s.b, s.c, s.d, s.e, s.f];
