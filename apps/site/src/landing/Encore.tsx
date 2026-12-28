import * as stylex from "@stylexjs/stylex";
import { galleryColor, paintColor } from "../tokens.stylex.ts";
import { ArrowUpRightIcon, Icon } from "inkling-ui/icons";
import { useLayoutEffect, useRef } from "react";
import { ScrollTrigger } from "gsap/ScrollTrigger";
import { gsap } from "gsap";
import { PRINTS, type Print } from "./keepsakes.ts";
import { site, media } from "./site.stylex.ts";
import { type } from "./type.ts";
import { original } from "../media.ts";

const order = ["arashi", "aurora", "shower", "apollo", "earth", "wheat", "wave"];
export function Encore({ print, replay }: { print: Print; replay: () => void }) {
  const root = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const el = root.current;
    if (!el) return;
    gsap.registerPlugin(ScrollTrigger);
    const motion = gsap.matchMedia();
    motion.add("(prefers-reduced-motion: no-preference)", () => {
      function paint(progress: number) {
        const fraction = (start: number, length: number) =>
          Math.min(1, Math.max(0, (progress - start) / length));
        el?.style.setProperty("--size", String(1 - progress / 2));
        el?.style.setProperty("--dim", String(0.56 * fraction(0.24, 0.346)));
        el?.style.setProperty("--first", String(1 - fraction(0.24, 0.425)));
        el?.style.setProperty("--last", String(1 - fraction(0.372, 0.425)));
        el?.style.setProperty("--chip", String(1 - (1 - fraction(0.785, 0.173)) ** 3));
      }
      paint(0);
      const trigger = ScrollTrigger.create({
        trigger: el,
        start: "top top",
        end: "bottom bottom",
        onUpdate: (t) => paint(t.progress),
        onRefresh: (t) => paint(t.progress),
      });
      return () => {
        trigger.kill();
        paint(1);
      };
    });
    const refresh = gsap.delayedCall(0.11, () => ScrollTrigger.refresh());
    const observer = new ResizeObserver(() => refresh.restart(true));
    const faq = document.getElementById("questions");
    if (faq) observer.observe(faq);
    return () => {
      observer.disconnect();
      refresh.kill();
      motion.revert();
    };
  }, []);
  const other = order.filter((id) => id !== print.id).map((id) => PRINTS.find((p) => p.id === id)!);
  function picture(item: Print, side = false) {
    return (
      <div key={item.id} {...stylex.props(s.tile, item === print && s.main)}>
        <img
          loading="lazy"
          src={original(`things/${item.file}`)}
          alt={item === print ? print.title : ""}
          {...stylex.props(s.image, side && s.side)}
        />
      </div>
    );
  }
  return (
    <section id="again" ref={root} aria-label="Rediscover your picture" {...stylex.props(s.root)}>
      <div {...stylex.props(s.frame)}>
        <div {...stylex.props(s.wall)}>
          <div {...stylex.props(s.band)}>
            {picture(other[0])}
            {picture(other[1])}
          </div>
          <div {...stylex.props(s.middle)}>
            {picture(other[2], true)}
            {picture(print)}
            {picture(other[3], true)}
          </div>
          <div {...stylex.props(s.band)}>
            {picture(other[4])}
            {picture(other[5])}
          </div>
        </div>
        <h2 {...stylex.props(type.display, s.heading)}>
          <span {...stylex.props(s.word)}>There</span>{" "}
          <em {...stylex.props(type.accent, s.word, s.second)}>it is.</em>
        </h2>
        <button
          type="button"
          onClick={replay}
          aria-label={`Find ${print.title} again in the search wall`}
          {...stylex.props(stylex.defaultMarker(), s.button)}
        >
          <span {...stylex.props(s.query)}>“{print.query}”</span>
          <span aria-hidden="true" {...stylex.props(s.arrow)}>
            <Icon icon={ArrowUpRightIcon} size={15} strokeWidth={2.6} />
          </span>
        </button>
      </div>
    </section>
  );
}
const phone = "@media (max-width:767px)";
const s = stylex.create({
  root: {
    backgroundColor: paintColor.night,
    height: {
      default: "234svh",
      "@media (max-width:767px) and (prefers-reduced-motion:no-preference)": "204svh",
      [media.reduced]: "auto",
    },
    "--g": "clamp(6px,.9vw,14px)",
    "--size": "0.5",
    "--dim": "0.56",
    "--first": "0",
    "--last": "0",
    "--chip": "1",
  },
  frame: {
    position: { default: "sticky", [media.reduced]: "relative" },
    top: 0,
    display: "grid",
    placeItems: "center",
    height: "100svh",
    overflow: "clip",
    containerType: "inline-size",
  },
  wall: {
    position: "absolute",
    width: "100%",
    display: "grid",
    gap: "var(--g)",
    gridTemplateRows: "calc(25svh - var(--g)) calc(100svh * var(--size)) calc(25svh - var(--g))",
    transform: { default: null, [phone]: "scale(calc(1.4 - .4 * var(--size)))" },
  },
  band: { display: "grid", gridTemplateColumns: "1fr 1fr", gap: "var(--g)" },
  middle: {
    display: "grid",
    gridTemplateColumns: "minmax(0,1fr) calc(100% * var(--size)) minmax(0,1fr)",
    gap: "var(--g)",
    justifyContent: "center",
  },
  tile: {
    position: "relative",
    overflow: "clip",
    borderRadius: { default: 16, [phone]: 10 },
    backgroundColor: galleryColor.tile,
  },
  main: {
    "::after": {
      position: "absolute",
      content: "''",
      inset: 0,
      backgroundColor: galleryColor.veil,
      opacity: "var(--dim)",
    },
  },
  image: { position: "absolute", inset: 0, width: "100%", height: "100%", objectFit: "cover" },
  side: {
    width: "calc((50cqw - 2 * var(--g)) * var(--size))",
    left: "50%",
    maxWidth: "none",
    transform: "translateX(-50%)",
  },
  heading: {
    position: "relative",
    textAlign: "center",
    fontSize: { default: "min(8.2vw,14svh,140px)", [phone]: "min(15vw,13svh)" },
    lineHeight: 1,
    fontWeight: 850,
    letterSpacing: "-.065em",
    pointerEvents: "none",
  },
  word: {
    "--offset": "var(--first)",
    display: "block",
    width: "fit-content",
    margin: "-.06em auto",
    padding: "0 .16em .11em",
    backgroundImage: galleryColor.sweep,
    backgroundSize: "300% 100%",
    backgroundPosition: "calc(100% * var(--offset)) 0",
    backgroundClip: "text",
    color: "transparent",
    filter: "blur(calc(3px * var(--offset)))",
    whiteSpace: "nowrap",
  },
  second: { "--offset": "var(--last)" },
  button: {
    position: "absolute",
    top: { default: "calc(50% + min(9.6vw,16svh,164px))", [phone]: "calc(50% + min(21vw,16svh))" },
    opacity: "var(--chip)",
    translate: "0 calc(20px * (1 - var(--chip)))",
    display: "flex",
    alignItems: "center",
    gap: { default: 12, [phone]: 6 },
    maxWidth: { default: "100%", [phone]: "58%" },
    padding: { default: "0 6px 0 15px", [phone]: "0 6px 0 10px" },
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: paintColor.cream,
    borderRadius: 80,
    backgroundColor: { default: paintColor.cream, ":hover": paintColor.peach },
    color: paintColor.ink,
    height: 42,
    fontFamily: site.mono,
    fontWeight: 500,
    fontSize: { default: 13, [phone]: "clamp(10px,2.95vw,13px)" },
    cursor: "pointer",
    transition: `background-color .3s, transform .4s ${site.ease}`,
    transform: { default: null, ":hover": "translateY(-3px)" },
  },
  query: { overflow: "hidden", whiteSpace: "nowrap", textOverflow: "ellipsis" },
  arrow: {
    display: "grid",
    placeItems: "center",
    width: 28,
    height: 28,
    flexShrink: 0,
    font: "18px system-ui",
    backgroundColor: paintColor.ink,
    color: paintColor.cream,
    borderRadius: "50%",
    transition: `transform .45s ${site.ease}`,
    transform: { default: null, [stylex.when.ancestor(":hover")]: "rotate(-45deg)" },
  },
});
