import * as stylex from "@stylexjs/stylex";
import { paintColor as c } from "@inkling/ui/tokens.stylex";
import { useEffect, useRef, useState } from "react";
import { LiveBlot } from "../pages/LiveBlot.tsx";
import { Window, shot } from "./Window.tsx";
import { useScrollProgress } from "./scrollMotion.ts";
import { type } from "./type.ts";
import { base } from "./shared.ts";
import { site, media } from "./site.stylex.ts";
import { PRINTS, type Print } from "./keepsakes.ts";
import { PrintDeck } from "./PrintDeck.tsx";
import { HeadPrints } from "./HeadPrints.tsx";
import { HeroActions } from "./HeroActions.tsx";
import { original, picture, pictureSource } from "../media.ts";

// The meadow covers a box as wide as the page and max(100vh, 900px) tall, scaled by 1.06. On a
// screen no wider than 8:9 it is always fitted by height, so the portrait crop draws the same.
export const portrait = "(max-aspect-ratio: 8/9)";
export const meadowSizes = {
  portrait: "max(95vh, 848px)",
  landscape: "max(106vw, 189vh, 1696px)",
};

export function Hero({
  print,
  remember,
  find,
}: {
  print: Print;
  remember: (item: Print) => void;
  find: (item: Print) => void;
}) {
  const root = useRef<HTMLElement>(null);
  const stage = useScrollProgress<HTMLDivElement>(0.8);
  const trigger = useRef<HTMLButtonElement>(null);
  const fan = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    const el = root.current;
    if (!el || window.matchMedia("(pointer: coarse), (prefers-reduced-motion: reduce)").matches)
      return;
    const move = (e: PointerEvent) => {
      el.style.setProperty("--mx", (e.clientX / window.innerWidth - 0.5).toFixed(3));
      el.style.setProperty("--my", (e.clientY / window.innerHeight - 0.5).toFixed(3));
    };
    el.addEventListener("pointermove", move);
    return () => el.removeEventListener("pointermove", move);
  }, []);
  useEffect(() => {
    if (!open) return;
    const outside = (e: Event) => {
      if (
        e.target instanceof Node &&
        !trigger.current?.contains(e.target) &&
        !fan.current?.contains(e.target)
      )
        setOpen(false);
    };
    const escape = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpen(false);
        trigger.current?.focus({ preventScroll: true });
      }
    };
    const events = new AbortController();
    const options = { signal: events.signal };
    document.addEventListener("pointerdown", outside, options);
    document.addEventListener("focusin", outside, options);
    document.addEventListener("keydown", escape, options);
    return () => events.abort();
  }, [open]);
  function shuffle() {
    setOpen(!open);
    if (open) return;
    stage.current?.querySelector<HTMLButtonElement>('[data-step="1"]')?.click();
    if (!window.matchMedia("(prefers-reduced-motion: reduce)").matches)
      trigger.current
        ?.querySelector("svg")
        ?.animate(
          [
            { scale: "1.14 .72" },
            { scale: ".88 1.13", translate: "0 -16%" },
            { scale: "1", translate: "0 0" },
          ],
          { duration: 560, easing: "cubic-bezier(.22,1,.36,1)" },
        );
  }
  return (
    <section aria-labelledby="hero-heading" ref={root} {...stylex.props(s.hero)}>
      <div {...stylex.props(s.scene)}>
        <picture>
          <source
            media={portrait}
            {...pictureSource("art/meadow-portrait", meadowSizes.portrait)}
          />
          <img
            alt=""
            fetchPriority="high"
            {...picture("art/meadow", meadowSizes.landscape)}
            {...stylex.props(s.meadow)}
          />
        </picture>
        <div {...stylex.props(s.fade)} />
      </div>
      <div {...stylex.props(s.copy)}>
        <div {...stylex.props(s.pool)} />
        <h1 id="hero-heading" {...stylex.props(s.rise, s.heading)}>
          <span {...stylex.props(s.line)}>finally, you can</span>{" "}
          <span {...stylex.props(s.line)}>
            just{" "}
            <span data-ring="" {...stylex.props(s.ring)}>
              <em {...stylex.props(type.accent, s.em)}>find it.</em>
              <svg
                viewBox="0 0 320 120"
                preserveAspectRatio="none"
                aria-hidden="true"
                {...stylex.props(s.svg)}
              >
                <path
                  d="M214 12C120 2 22 22 10 58C-2 96 92 112 178 108C262 104 314 84 310 54C306 24 232 8 142 16"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="4"
                  strokeLinecap="round"
                  vectorEffect="non-scaling-stroke"
                  pathLength="1"
                  strokeDasharray="1"
                  {...stylex.props(s.draw)}
                />
              </svg>
            </span>
          </span>
        </h1>
        <p {...stylex.props(type.body, s.rise, s.lede)}>
          A private visual library for everything worth keeping. Save it in a second, then describe
          it to get it back. No folders, no tags.
        </p>
        <div {...stylex.props(s.rise, s.actions)}>
          <HeroActions />
        </div>
        <HeadPrints print={print} open={open} />
      </div>
      <div ref={stage} {...stylex.props(s.stage)}>
        <button
          ref={trigger}
          type="button"
          aria-label={open ? "Close pictures" : "Shuffle the pictures"}
          aria-expanded={open}
          aria-controls="blot-pictures"
          onClick={shuffle}
          {...stylex.props(base.button, base.focus, s.peek)}
        >
          <LiveBlot
            pose={{ state: "inkling-drift", expression: open ? "surpris" : "neutre" }}
            size={168}
            fluid="clamp(90px,11vw,168px)"
            tone="ink"
            follow
          />
        </button>
        <div
          ref={fan}
          id="blot-pictures"
          role="group"
          aria-label="Pick a picture to find"
          inert={!open}
          {...stylex.props(s.fan)}
        >
          {PRINTS.slice(0, 4).map((item, i) => (
            <button
              key={item.id}
              type="button"
              aria-label={`Find ${item.title}`}
              onClick={() => {
                setOpen(false);
                find(item);
              }}
              {...stylex.props(
                base.button,
                base.focus,
                s.print,
                i > 0 && s.overlap,
                s.slot(i),
                open && s.open,
              )}
            >
              <img
                src={original(`things/${item.file}`)}
                alt=""
                draggable={false}
                // The full print, as the cards further down load it anyway. The fan stays folded
                // away until it is opened, so these wait for the meadow.
                fetchPriority="low"
                {...stylex.props(s.printImage)}
              />
            </button>
          ))}
        </div>
        <div {...stylex.props(s.app)}>
          <Window>
            <img
              {...picture("app/library", "min(100vw - 40px, 1200px)")}
              width="2176"
              height="1360"
              alt="The inkling library: saved posts, notes, a book, photos and a quote in one grid"
              {...stylex.props(shot.image)}
            />
          </Window>
        </div>
        <PrintDeck remember={remember} find={find} />
        <figure {...stylex.props(s.float, s.quote)}>
          <blockquote {...stylex.props(s.seneca)}>
            “It is not that we have a short time to live, but that we waste a lot of it.”
          </blockquote>
          <figcaption {...stylex.props(s.caption)}>quote · Seneca</figcaption>
        </figure>
        <figure {...stylex.props(s.float, s.moon)}>
          <img
            src={original("things/earthrise")}
            alt=""
            // Hidden on narrow screens, where lazy keeps it from loading at all.
            loading="lazy"
            {...stylex.props(s.photo)}
          />
          <figcaption {...stylex.props(s.caption)}>found by “moon from orbit”</figcaption>
        </figure>
      </div>
    </section>
  );
}
const rise = stylex.keyframes({ from: { opacity: 0, transform: "translateY(26px)" } });
const peek = stylex.keyframes({ from: { opacity: 0, transform: "translateY(-40%)" } });
const draw = stylex.keyframes({
  from: { strokeDashoffset: 1, opacity: 0 },
  "1%": { opacity: 1 },
  to: { strokeDashoffset: 0, opacity: 1 },
});
const s = stylex.create({
  hero: {
    position: "relative",
    isolation: "isolate",
    paddingTop: "clamp(104px,12.5vh,142px)",
    paddingBottom: { default: 132, [media.tablet]: 162 },
    overflow: "clip",
    "--mx": "0",
    "--my": "0",
  },
  scene: {
    position: "absolute",
    inset: "0 0 auto",
    height: "max(100vh,900px)",
    zIndex: -1,
    overflow: "hidden",
  },
  meadow: {
    width: "100%",
    height: "100%",
    objectFit: "cover",
    objectPosition: "50% 40%",
    transform: "scale(1.06) translate(calc(var(--mx)*-14px), calc(var(--my)*-10px))",
    transitionProperty: "transform",
    transitionDuration: ".6s",
    transitionTimingFunction: site.ease,
  },
  fade: {
    position: "absolute",
    inset: "auto 0 -2px",
    height: 262,
    backgroundImage: `linear-gradient(transparent,${c.paper})`,
  },
  copy: {
    position: "relative",
    isolation: "isolate",
    display: "grid",
    gridTemplateColumns: "minmax(0,1fr)",
    justifyItems: "center",
    textAlign: "center",
    color: c.cream,
    paddingInline: 20,
  },
  pool: {
    position: "absolute",
    inset: "-60px 0 -150px",
    zIndex: -1,
    pointerEvents: "none",
    backgroundImage: `radial-gradient(46% 43% at 50% 56%,${c.pool66},${c.pool34} 55%,transparent 100%)`,
  },
  rise: {
    animationName: { default: rise, [media.reduced]: "none" },
    animationDuration: "1s",
    animationFillMode: "both",
    animationTimingFunction: site.ease,
  },
  heading: {
    animationDelay: ".08s",
    margin: "20px 0 0",
    fontSize: { default: "clamp(46px, 7.3vw, 110px)", "@media (max-width: 370px)": "12.15vw" },
    lineHeight: 1,
    letterSpacing: "-.052em",
    fontWeight: 850,
    textShadow: `0 10px 40px ${c.haze40}`,
  },
  line: { display: "block" },
  em: { letterSpacing: "-.03em" },
  ring: {
    position: "relative",
    display: "inline-block",
    marginLeft: ".1em",
    paddingInline: ".1em",
  },
  svg: {
    position: "absolute",
    left: "-8%",
    top: "-6%",
    width: "117%",
    height: "120%",
    overflow: "visible",
    pointerEvents: "none",
    color: c.peach,
  },
  draw: {
    animationName: { default: draw, [media.reduced]: "none" },
    animationDuration: "1.1s",
    animationDelay: ".9s",
    animationFillMode: "both",
    animationTimingFunction: site.ease,
  },
  lede: {
    animationDelay: ".18s",
    maxWidth: 540,
    marginTop: 28,
    fontSize: "clamp(16px,1.3vw,18px)",
    fontWeight: 480,
    textWrap: "balance",
    textShadow: `0 1px 16px ${c.haze70}`,
  },
  actions: {
    animationDelay: ".26s",
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    justifyContent: "center",
    gap: 22,
    marginTop: 24,
  },
  stage: {
    position: "relative",
    width: "min(1180px,100% - 40px)",
    marginInline: "auto",
    marginTop: { default: "clamp(62px,8vh,100px)", [media.phone]: "max(82px,8vh)" },
    "--p": "0",
  },
  app: {
    position: "relative",
    zIndex: 1,
    transform: {
      default:
        "perspective(1600px) rotateX(calc((1 - var(--p))*12deg)) scale(calc(.92 + var(--p)*.08))",
      [media.reduced]: "none",
    },
    transformOrigin: "50% 0",
  },
  peek: {
    position: "absolute",
    right: { default: "8%", [media.tablet]: 0 },
    top: 0,
    zIndex: 3,
    borderRadius: "50%",
    transform: "translateY(calc(-84% - var(--p)*4px))",
    filter: `drop-shadow(0 12px 14px ${c.shadow45})`,
    animationName: { default: peek, [media.reduced]: "none" },
    animationDelay: ".7s",
    animationDuration: "1.2s",
    animationFillMode: "backwards",
    animationTimingFunction: site.ease,
    rotate: { default: "0deg", ":hover": "9deg" },
    transitionProperty: "rotate",
    transitionDuration: ".45s",
  },
  fan: {
    position: "absolute",
    zIndex: 5,
    right: { default: 0, "@media (max-width: 1199px)": "24%", [media.phone]: 96 },
    bottom: { default: "calc(100% + min(10vw,150px))", "@media (max-width: 1199px)": "auto" },
    top: { default: "auto", "@media (max-width: 1199px)": -40, [media.phone]: -60 },
    width: {
      default: "min(50% - 308px, 340px)",
      "@media (max-width: 1199px)": "min(54vw,312px)",
      [media.phone]: "min(65%,220px)",
    },
    display: "flex",
    alignItems: "center",
  },
  print: {
    position: "relative",
    flex: "0 0 31%",
    borderRadius: 9,
    backgroundColor: c.cream,
    transformOrigin: "50% 70%",
    boxShadow: `0 12px 30px -8px ${c.ink}`,
    transform: "translate(calc((1.5 - var(--i))*75%),140%) scale(.22)",
    opacity: 0,
    transitionProperty: "transform,opacity,translate",
    transitionDuration: { default: ".37s,.25s,.32s", [media.reduced]: "0s" },
    transitionTimingFunction: site.ease,
    translate: { default: "none", ":hover": "0 -16%", ":focus-visible": "0 -16%" },
    zIndex: { default: 0, ":hover": 1, ":focus-visible": 1 },
  },
  overlap: { marginLeft: "-8%" },
  slot: (i: number) => ({
    "--i": String(i),
    "--angle": `${i * 10 - 15}deg`,
    "--lift": i === 0 || i === 3 ? "12%" : "0%",
  }),
  open: {
    opacity: 1,
    transform: "translateY(var(--lift)) rotate(var(--angle))",
    transitionDuration: { default: ".65s,.28s,.32s", [media.reduced]: "0s" },
    transitionTimingFunction: "cubic-bezier(.2,.9,.2,1.08)",
    transitionDelay: {
      default: "calc(var(--i)*48ms),calc(var(--i)*48ms),0s",
      [media.reduced]: "0s",
    },
  },
  printImage: {
    display: "block",
    boxSizing: "border-box",
    width: "100%",
    aspectRatio: "1.12",
    objectFit: "cover",
    border: "4px solid transparent",
    borderBottomWidth: { default: 12, [media.phone]: 8 },
    borderRadius: "inherit",
  },
  float: {
    display: { default: "block", [media.tablet]: "none" },
    boxSizing: "border-box",
    position: "absolute",
    zIndex: 2,
    margin: 0,
    padding: 8,
    borderRadius: 14,
    backgroundColor: c.cream,
    boxShadow: `0 24px 50px -22px ${c.shadow60}`,
    transitionProperty: "transform",
    transitionTimingFunction: site.ease,
    transitionDuration: ".7s",
  },
  quote: {
    width: 250,
    right: "max(-66px,calc(50% - 50vw + 30px))",
    top: "38%",
    transform: {
      default:
        "rotate(4deg) translate(calc(var(--mx)*40px),calc((1 - var(--p))*130px + var(--my)*28px))",
      [media.reduced]: "rotate(4deg)",
    },
  },
  seneca: {
    margin: 0,
    padding: "10px 8px 4px",
    fontFamily: site.serif,
    fontStyle: "italic",
    fontSize: 18,
    lineHeight: 1.35,
  },
  caption: { padding: "8px 4px 2px", fontFamily: site.mono, fontSize: 11, color: c.ink64 },
  moon: {
    width: { default: 176, "@media (max-width: 1100px)": 132 },
    left: "max(-36px,calc(50% - 50vw + 40px))",
    bottom: { default: -34, "@media (max-height: 720px)": 22 },
    transform: {
      default:
        "rotate(3deg) translate(calc(var(--mx)*54px), calc((1 - var(--p))*180px + var(--my)*36px))",
      [media.reduced]: "rotate(3deg)",
    },
  },
  photo: { display: "block", width: "100%", borderRadius: 8 },
});
