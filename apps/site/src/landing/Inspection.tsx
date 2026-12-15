import * as stylex from "@stylexjs/stylex";
import { galleryColor, paintColor } from "@inkling/ui/tokens.stylex";
import { useLayoutEffect, useState, useRef, type PointerEvent } from "react";
import { Arrow } from "./Arrow.tsx";
import { Mark } from "./Mark.tsx";
import { media, site } from "./site.stylex.ts";
import { type } from "./type.ts";
import type { PlateData } from "./Showcase.tsx";
import { original } from "../media.ts";

export function Inspection({
  plates,
  index,
  dismiss,
}: {
  plates: PlateData[];
  index: number;
  dismiss: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const screen = useRef<HTMLButtonElement>(null);
  const [cursor, move] = useState(index);
  const [large, magnify] = useState(false);
  const current = plates[cursor];
  const drag = useRef({ x: 0, y: 0, moved: false });
  useLayoutEffect(() => {
    const node = dialog.current;
    if (!node) return;
    const page = document.documentElement;
    const original = page.style.overflow;
    node.showModal();
    page.style.overflow = "hidden";
    return () => {
      node.close();
      page.style.overflow = original;
    };
  }, []);
  function advance(delta: number) {
    move((n) => (n + plates.length + delta) % plates.length);
    magnify(false);
    screen.current?.style.removeProperty("--origin");
  }
  function aim(e: PointerEvent<HTMLButtonElement>) {
    const target = e.currentTarget;
    const rect = target.getBoundingClientRect();
    target.style.setProperty(
      "--origin",
      `${100 * Math.max(0, Math.min(1, (e.clientX - rect.x) / rect.width))}% ${100 * Math.max(0, Math.min(1, (e.clientY - rect.y) / rect.height))}%`,
    );
  }
  const toggle = () => magnify((v) => !v);
  return (
    <dialog
      ref={dialog}
      {...stylex.props(s.modal)}
      aria-label="Inside inkling"
      data-lenis-prevent=""
      onCancel={dismiss}
      onKeyDown={(e) => {
        const dir = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
        if (dir) {
          e.preventDefault();
          advance(dir);
        }
      }}
    >
      <div {...stylex.props(s.scenery)}>
        {plates.map((p) => (
          <img
            key={p.id}
            alt=""
            src={original(`art/${p.art}`)}
            {...stylex.props(s.photo, s.art, p === current && s.visible)}
          />
        ))}
      </div>
      <button
        type="button"
        aria-label="Close gallery"
        onClick={dismiss}
        {...stylex.props(s.control, s.pill, s.exit)}
      >
        <Mark kind="close" size={18} />
      </button>
      <header aria-live="polite" {...stylex.props(s.caption)}>
        <span {...stylex.props(type.kicker, s.count)}>
          0{cursor + 1} / 0{plates.length}
        </span>
        <h2 key={current.id} {...stylex.props(type.display, s.name)}>
          {current.title}
        </h2>
      </header>
      <button
        ref={screen}
        type="button"
        aria-label={large ? "Zoom out" : "Zoom in"}
        aria-pressed={large}
        {...stylex.props(s.stage, s.size(current.w / current.h), large && s.out)}
        onPointerDown={(e) => {
          drag.current = { x: e.clientX, y: e.clientY, moved: false };
          e.currentTarget.setPointerCapture(e.pointerId);
          aim(e);
        }}
        onPointerMove={(e) => {
          if (e.pointerType === "mouse" || large) aim(e);
        }}
        onPointerUp={(e) => {
          const d = drag.current;
          const x = d.x - e.clientX,
            y = d.y - e.clientY;
          d.moved = Math.hypot(x, y) > 10;
          if (!large && Math.abs(x) > 42 && Math.abs(x) > Math.abs(y)) advance(Math.sign(x));
        }}
        onClick={(e) => {
          if (!e.detail || !drag.current.moved) toggle();
        }}
      >
        {plates.map((p, i) => {
          const active = p === current;
          return (
            <img
              key={p.id}
              alt={p.alt}
              width={p.w}
              height={p.h}
              draggable={false}
              aria-hidden={!active}
              src={original(`app/${p.shot}`)}
              {...stylex.props(
                s.photo,
                s.slide,
                (i - cursor + plates.length) % plates.length > plates.length / 2 && s.left,
                active && s.visible,
                active && large && s.zoom,
              )}
            />
          );
        })}
      </button>
      <div {...stylex.props(s.pill, s.controls)}>
        <button
          type="button"
          aria-label="Previous screen"
          onClick={() => advance(-1)}
          {...stylex.props(s.control)}
        >
          <Arrow previous />
        </button>
        <button type="button" {...stylex.props(s.control, s.label)} onClick={toggle}>
          {large ? "Zoom out" : "Zoom in"}
        </button>
        <button
          type="button"
          aria-label="Next screen"
          onClick={() => advance(1)}
          {...stylex.props(s.control)}
        >
          <Arrow />
        </button>
      </div>
    </dialog>
  );
}
const iris = stylex.keyframes({
  from: { clipPath: "inset(30% 24% round 28px)" },
  to: { clipPath: "inset(0 round 0)" },
});
const rise = stylex.keyframes({
  from: { opacity: 0, transform: "translateY(16px)" },
  to: { opacity: 1, transform: "none" },
});
const arrive = stylex.keyframes({
  from: {
    opacity: 0.25,
    transform: "perspective(1600px) rotateX(12deg) scale(.92) translateY(20px)",
  },
  to: { opacity: 1, transform: "none" },
});
const short = "@media (max-height:530px)";
const mobile = "@media (max-width:640px)";
const s = stylex.create({
  modal: {
    position: "fixed",
    width: "100%",
    height: "100%",
    maxWidth: "none",
    maxHeight: "none",
    padding: 0,
    margin: 0,
    borderWidth: 0,
    overflow: "hidden",
    isolation: "isolate",
    color: paintColor.cream,
    backgroundColor: paintColor.night,
    display: "grid",
    placeContent: "center",
    placeItems: "center",
    gridTemplateColumns: "100%",
    gridTemplateRows: {
      default: "78px min(61.925vw,916px,100dvh - 222px) 52px",
      [short]: "38px calc(100dvh - 140px) 52px",
    },
    gap: { default: 26, [short]: 12 },
    textAlign: "center",
    animationName: { default: iris, [media.reduced]: "none" },
    animationDuration: ".52s",
    animationTimingFunction: site.ease,
    "::backdrop": { backgroundColor: galleryColor.backdrop },
  },
  scenery: {
    position: "absolute",
    inset: 0,
    zIndex: -1,
    opacity: 0.7,
    isolation: "isolate",
    animationName: { default: rise, [media.reduced]: "none" },
    animationDuration: ".66s",
    animationTimingFunction: site.ease,
    "::after": {
      content: "''",
      position: "absolute",
      inset: 0,
      backgroundImage: `linear-gradient(${galleryColor.shade},transparent 26%)`,
    },
  },
  photo: {
    position: "absolute",
    inset: 0,
    width: "100%",
    height: "100%",
    objectFit: "cover",
    mixBlendMode: "plus-lighter",
    opacity: 0,
  },
  art: {
    transform: "scale(1.1)",
    transition: {
      default: `opacity .5s ease-in-out, transform .7s ${site.ease}`,
      [media.reduced]: "none",
    },
  },
  slide: {
    translate: "7% 0",
    transformOrigin: "var(--origin,50% 50%)",
    transition: {
      default: `transform .54s ${site.ease}, translate .52s ${site.ease},opacity .36s ease-in-out`,
      [media.reduced]: "none",
    },
  },
  left: { translate: "-7% 0" },
  visible: { opacity: 1, transform: "none", translate: "0 0" },
  zoom: { transform: { default: "scale(2.1)", [mobile]: "scale(3.1)" } },
  caption: {
    maxWidth: { default: "calc(100% - 128px)", [mobile]: "90%" },
    textShadow: `0 2px 18px ${paintColor.ink}`,
  },
  count: { color: "inherit", display: { default: "inline", [short]: "none" } },
  name: {
    marginTop: 8,
    fontSize: { default: "clamp(25px,3vw,42px)", [short]: 20 },
    animationName: { default: rise, [media.reduced]: "none" },
    animationDuration: ".52s",
    animationTimingFunction: site.ease,
  },
  size: (ratio: number) => ({ "--ratio": String(ratio) }),
  stage: {
    isolation: "isolate",
    position: "relative",
    overflow: "hidden",
    width: { default: "min(92vw,1360px,calc((100dvh - 222px)*var(--ratio)))", [short]: "auto" },
    maxWidth: "92vw",
    height: { default: "auto", [short]: "calc(100dvh - 140px)" },
    aspectRatio: "var(--ratio)",
    cursor: "zoom-in",
    padding: 0,
    borderWidth: 0,
    touchAction: "none",
    backgroundColor: paintColor.night,
    borderRadius: "clamp(8px,1.4vw,20px)",
    boxShadow: `0 32px 95px -24px ${paintColor.ink}`,
    transition: {
      default: `width .55s ${site.ease},aspect-ratio .55s ${site.ease}`,
      [media.reduced]: "none",
    },
    animationName: { default: arrive, [media.reduced]: "none" },
    animationDuration: ".64s",
    animationTimingFunction: site.ease,
  },
  out: { cursor: "zoom-out" },
  pill: { backgroundColor: paintColor.cream, boxShadow: `0 14px 38px -10px ${paintColor.ink}` },
  controls: { display: "flex", alignItems: "center", padding: 3, borderRadius: 44 },
  control: {
    display: "grid",
    placeItems: "center",
    height: 46,
    minWidth: 46,
    borderWidth: 0,
    padding: 0,
    borderRadius: 50,
    cursor: "pointer",
    color: paintColor.ink,
    backgroundColor: { default: "transparent", ":hover": paintColor.peach },
    transition: "background-color .3s",
    outlineColor: paintColor.peach,
  },
  exit: {
    position: "absolute",
    right: "max(16px,3vw)",
    top: "max(20px,3vh)",
    zIndex: 1,
    backgroundColor: { default: paintColor.cream, ":hover": paintColor.peach },
  },
  label: {
    width: 110,
    fontFamily: site.sans,
    fontSize: 14,
    fontWeight: 650,
    lineHeight: 1,
    paddingTop: 2,
  },
});
