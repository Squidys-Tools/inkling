import * as stylex from "@stylexjs/stylex";
import { paintColor } from "@inkling/ui/tokens.stylex";
import { useLayoutEffect, useRef, useState, useEffectEvent } from "react";
import { Arrow } from "./Arrow.tsx";
import { draggableCardStack } from "./draggableCardStack.ts";
import { PRINTS, type Print } from "./keepsakes.ts";
import { media, site } from "./site.stylex.ts";
import { original } from "../media.ts";

type Action = (item: Print) => void;
export function PrintDeck({ remember, find }: { remember: Action; find: Action }) {
  const deck = useRef<HTMLDivElement>(null);
  const controls = useRef<ReturnType<typeof draggableCardStack>>(undefined);
  const [current, setCurrent] = useState(0);
  const [dragging, setDragging] = useState(false);
  const select = useEffectEvent((i: number) => {
    setCurrent(i);
    remember(PRINTS[i]);
  });
  useLayoutEffect(() => {
    if (!deck.current) return;
    const stack = draggableCardStack(deck.current, select, setDragging);
    controls.current = stack;
    return () => {
      stack.dispose();
      controls.current = undefined;
    };
  }, []);
  return (
    <div id="prints" {...stylex.props(s.mount)}>
      <div
        data-card-stack=""
        data-dragging={dragging}
        role="toolbar"
        aria-label="Drag a picture or use the arrow keys"
        {...stylex.props(s.enter)}
        onKeyDown={(event) => {
          if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
          event.preventDefault();
          event.stopPropagation();
          controls.current?.advance(event.key === "ArrowLeft" ? -1 : 1);
        }}
      >
        <div
          ref={deck}
          {...stylex.props(s.deck, dragging && s.grab)}
          data-stack-deck=""
          role="slider"
          aria-valuemin={1}
          aria-valuemax={PRINTS.length}
          aria-valuenow={current + 1}
          aria-valuetext={PRINTS[current].title}
          aria-label={`Card ${current + 1} of ${PRINTS.length}`}
          tabIndex={0}
          aria-roledescription="carousel"
        >
          {PRINTS.map((item, i) => (
            <figure
              key={item.id}
              data-stack-card=""
              data-active={i === current}
              aria-hidden={i !== current}
              {...stylex.props(s.card, i !== 0 && s.hidden)}
            >
              <img
                src={original(`things/${item.file}`)}
                alt={item.title}
                draggable={false}
                // The full print, shared with the cards that fly in below the hero. Only the top
                // card shows until the deck is dealt.
                fetchPriority={i === 0 ? undefined : "low"}
                {...stylex.props(s.photo)}
              />
            </figure>
          ))}
        </div>
        <div aria-live="polite" {...stylex.props(s.captions, dragging && s.hidden)}>
          {PRINTS.map((item, i) => {
            const offset = (i - current + PRINTS.length) % PRINTS.length;
            const state =
              offset === 0
                ? "active"
                : offset === 1
                  ? "next"
                  : offset === PRINTS.length - 1
                    ? "previous"
                    : "hidden";
            return (
              <span
                key={item.id}
                data-stack-caption=""
                data-caption-state={state}
                aria-hidden={i !== current}
                {...stylex.props(s.caption, s[state])}
              >
                {item.title}
              </span>
            );
          })}
        </div>
        <div {...stylex.props(s.tools)}>
          <button
            type="button"
            data-step="-1"
            onClick={() => controls.current?.advance(-1)}
            aria-label="Previous picture"
            {...stylex.props(s.button)}
          >
            <Arrow previous />
          </button>
          <button
            type="button"
            onClick={() => find(PRINTS[current])}
            {...stylex.props(s.button, s.find)}
          >
            Find this
          </button>
          <button
            type="button"
            data-step="1"
            onClick={() => controls.current?.advance(1)}
            aria-label="Next picture"
            {...stylex.props(s.button)}
          >
            <Arrow />
          </button>
        </div>
      </div>
    </div>
  );
}
const develop = stylex.keyframes({
  from: { opacity: 0, transform: "translate(24%,16%) rotate(12deg) scale(.74)" },
});
const s = stylex.create({
  mount: {
    position: "absolute",
    width: { default: "clamp(192px, 16.4vw, 244px)", [media.tablet]: "min(42vw, 166px)" },
    left: { default: "max(-68px, calc(50% - 50vw + 54px))", [media.tablet]: "16px" },
    top: { default: "13%", [media.tablet]: "auto" },
    bottom: { default: "auto", [media.tablet]: "-86px" },
    zIndex: { default: 4, ":hover": 6, ":focus-within": 6 },
    rotate: { default: "0deg", ":hover": "4deg", ":focus-within": "4deg" },
    scrollMarginTop: "110px",
    transform: {
      default:
        "rotate(-6deg) translate(calc(var(--mx, 0) * 26px), calc((1 - var(--p, 0)) * 80px + var(--my, 0) * 18px))",
      [media.tablet]: "rotate(-6deg) translateY(calc((1 - var(--p, 0)) * 24px))",
    },
    transition: {
      default: `transform .7s ${site.ease}, rotate .5s ${site.ease}`,
      [media.reduced]: "none",
    },
  },
  enter: {
    animationName: { default: develop, [media.reduced]: "none" },
    animationDuration: ".9s",
    animationDelay: ".45s",
    animationTimingFunction: site.ease,
    animationFillMode: "both",
  },
  deck: {
    position: "relative",
    width: "100%",
    aspectRatio: "1.31",
    cursor: "grab",
    isolation: "isolate",
    touchAction: "none",
    userSelect: "none",
    outlineWidth: { default: null, ":focus-visible": "2px" },
    outlineStyle: { default: null, ":focus-visible": "solid" },
    outlineColor: paintColor.peach,
    outlineOffset: "8px",
    borderRadius: "39px",
  },
  grab: { cursor: "grabbing" },
  card: {
    position: "absolute",
    inset: 0,
    margin: 0,
    padding: { default: "7px 7px 30px", [media.tablet]: "5px 5px 23px" },
    overflow: "hidden",
    backgroundColor: paintColor.cream,
    borderRadius: { default: "16px", [media.tablet]: "11px" },
    cornerShape: "superellipse(2)",
    pointerEvents: "none",
    willChange: "transform, opacity",
    boxShadow: `0 10px 36px -12px ${paintColor.ink}, inset 0 0 0 1px ${paintColor.ink12}`,
  },
  photo: {
    display: "block",
    width: "100%",
    height: "100%",
    borderRadius: { default: "9px", [media.tablet]: "6px" },
    cornerShape: "inherit",
    objectFit: "cover",
  },
  captions: {
    display: "grid",
    position: "absolute",
    top: 0,
    left: 0,
    width: "100%",
    aspectRatio: "1.31",
    paddingBottom: { default: "7px", [media.tablet]: "5px" },
    alignItems: "end",
    pointerEvents: "none",
    zIndex: 2,
    fontFamily: site.mono,
    fontSize: { default: "12px", [media.tablet]: "10px" },
    fontWeight: 400,
    lineHeight: "normal",
    color: paintColor.ink,
  },
  caption: {
    gridArea: "1/1",
    textAlign: "center",
    opacity: 0,
    visibility: "hidden",
    filter: "blur(4px)",
    transform: "translateX(0%) rotate(0deg)",
    transformOrigin: "50% 100%",
    transitionProperty: "transform, opacity, filter, visibility",
    transitionDuration: { default: "560ms", [media.reduced]: "0s" },
    transitionTimingFunction: "cubic-bezier(.16,1,.3,1)",
  },
  hidden: { opacity: 0 },
  previous: { transform: "translateX(-16%) rotate(-7.5deg)" },
  next: { transform: "translateX(16%) rotate(7.5deg)" },
  active: { opacity: 1, visibility: "visible", filter: "blur(0px)" },
  tools: {
    display: "flex",
    justifyContent: "center",
    margin: "17px auto 0",
    backgroundColor: paintColor.cream,
    borderRadius: "90px",
    width: "max-content",
    boxShadow: `0 8px 28px -8px ${paintColor.ink}`,
  },
  button: {
    display: "grid",
    placeItems: "center",
    borderWidth: 0,
    padding: 0,
    width: { default: "39px", [media.tablet]: "40px" },
    height: { default: "39px", [media.tablet]: "40px" },
    color: paintColor.ink,
    backgroundColor: { default: paintColor.cream, ":hover": paintColor.peach },
    cursor: "pointer",
    borderRadius: "90px",
    transition: "background-color .3s",
  },
  find: {
    width: "auto",
    paddingTop: "1px",
    paddingInline: { default: "10px", [media.tablet]: "5px" },
    fontWeight: 650,
    fontSize: { default: "13px", [media.tablet]: "12px" },
    fontFamily: site.sans,
    lineHeight: "normal",
  },
});
