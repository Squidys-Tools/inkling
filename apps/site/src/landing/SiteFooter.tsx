import * as stylex from "@stylexjs/stylex";
import { ArrowRightIcon, Icon } from "inkling-ui/icons";
import { paintColor } from "../tokens.stylex.ts";
import { useEffect, useRef, useState } from "react";
import { site, media } from "./site.stylex.ts";
import { base } from "./shared.ts";
import { footerMotion } from "./footerMotion.ts";
import { usePlatform } from "../parts/platform.ts";
import { aspect, picture } from "../media.ts";
// The marquee pictures are one cap of the marquee's type tall (11vw, 15vw from 991px and 20vw from
// 767px) in a 16:10 box, so about 1.18 times the type size wide, and wider again when the
// painting is wider than the box.
function marqueeSizes(name: string) {
  const over = Math.max(1, aspect(name) / 1.6);
  const width = (vw: number) => `${Math.ceil(vw * 1.18 * over)}vw`;
  return `(max-width: 767px) ${width(20)}, (max-width: 991px) ${width(15)}, ${width(11)}`;
}

const repo = "https://github.com/getinkling/inkling";
const main = [
  ["Product", "/#library"],
  ["Download", "/download"],
  ["What’s new", "/changelog"],
  ["Privacy", "/privacy"],
  ["Meet the blot", "/about"],
];
const other = [
  ["GitHub", repo],
  ["Docs", `${repo}/tree/main/docs`],
  ["Roadmap", `${repo}/issues`],
];
const arrow = <Icon icon={ArrowRightIcon} size={14} strokeWidth={2.7} />;
function Links({ secondary = false }) {
  const [hover, setHover] = useState("");
  const [focus, setFocus] = useState("");
  return (
    <ul {...stylex.props(s.list)}>
      {(secondary ? other : main).map(([label, href]) => {
        const active = hover === label || focus === label;
        return (
          <li key={href}>
            <a
              href={href}
              target={secondary ? "_blank" : undefined}
              rel={secondary ? "noreferrer" : undefined}
              onPointerEnter={(e) => {
                if (e.pointerType === "mouse") setHover(label);
              }}
              onPointerLeave={() => setHover("")}
              onFocus={(e) => {
                if (e.currentTarget.matches(":focus-visible")) setFocus(label);
              }}
              onBlur={() => setFocus("")}
              {...stylex.props(base.link, s.link)}
            >
              <span
                aria-hidden="true"
                {...stylex.props(s.dash, secondary && s.smallDash, active && s.on)}
              />
              <span
                {...stylex.props(
                  s.name,
                  secondary && s.small,
                  active && s.slide,
                  hover !== "" && hover !== label && s.dim,
                  focus === label && s.focus,
                )}
              >
                {label}
              </span>
            </a>
          </li>
        );
      })}
    </ul>
  );
}
export function SiteFooter() {
  const ref = useRef<HTMLElement>(null);
  const platform = usePlatform();
  const [over, setOver] = useState(false);
  useEffect(() => {
    const root = ref.current?.closest<HTMLElement>("[data-footer-1]");
    if (!root) return;
    const query = matchMedia("(prefers-reduced-motion: reduce)");
    let undo: (() => void) | undefined;
    const sync = () => {
      undo?.();
      undo = query.matches ? undefined : footerMotion(root);
    };
    sync();
    query.addEventListener("change", sync);
    return () => {
      query.removeEventListener("change", sync);
      undo?.();
    };
  }, []);
  return (
    <footer ref={ref} data-footer="" {...stylex.props(s.footer)}>
      <div data-footer-frame="" {...stylex.props(s.frame)}>
        <div data-depth="1" {...stylex.props(s.top)}>
          <div {...stylex.props(s.cta)}>
            <h2 {...stylex.props(base.flush, s.heading)}>
              Save it now.
              <br />
              <em {...stylex.props(s.em)}>Find it later.</em>
            </h2>
            <a
              href="/download"
              onPointerEnter={(e) => {
                if (e.pointerType === "mouse") setOver(true);
              }}
              onPointerLeave={() => setOver(false)}
              {...stylex.props(base.link, base.focus, s.button)}
            >
              <span aria-hidden="true" {...stylex.props(s.fill, over && s.full)} />
              <span {...stylex.props(s.label, over && s.shift)}>
                {platform
                  ? `Download for ${{ darwin: "Mac", linux: "Linux", win32: "Windows" }[platform]}`
                  : "Download inkling"}
              </span>
              <span aria-hidden="true" {...stylex.props(s.arrow, over && s.move)}>
                <span {...stylex.props(s.icon, over && s.roll)}>{arrow}</span>
                <span {...stylex.props(s.icon, s.ghost, over && s.roll)}>{arrow}</span>
              </span>
            </a>
          </div>
          <nav aria-label="Footer" {...stylex.props(s.menu)}>
            <Links />
            <Links secondary />
          </nav>
        </div>
      </div>
      <div data-depth="0.45" {...stylex.props(s.closing)}>
        <a
          href="/download"
          aria-label="Get inkling"
          draggable={false}
          data-marquee=""
          {...stylex.props(base.link, base.focus, s.marquee)}
        >
          <span aria-hidden="true" data-marquee-track="" {...stylex.props(s.track)}>
            {["hills", "oaks", "ridges", "flowers"].map((name) => (
              <span data-marquee-copy="" key={name} {...stylex.props(s.copy)}>
                {["just", "find", "it", "picture"].map((word) => (
                  <span key={word} {...stylex.props(s.mask)}>
                    <span data-marquee-word="" {...stylex.props(s.word)}>
                      {word === "picture" ? (
                        <img
                          {...picture(`art/${name}`, marqueeSizes(`art/${name}`))}
                          alt=""
                          width="800"
                          height="500"
                          // These sit below the fold on every page, so the page's own pictures
                          // go first. Not lazy: the marquee slides them in from the side.
                          fetchPriority="low"
                          draggable={false}
                          {...stylex.props(s.image)}
                        />
                      ) : word === "it" ? (
                        <em {...stylex.props(s.em, s.it)}>it</em>
                      ) : (
                        word
                      )}
                    </span>
                  </span>
                ))}
              </span>
            ))}
          </span>
        </a>
      </div>
    </footer>
  );
}
const spring = "cubic-bezier(0.68,-0.54,0.27,1.54)";
const s = stylex.create({
  footer: {
    position: "relative",
    zIndex: 1,
    overflow: "hidden",
    color: paintColor.cream,
    backgroundColor: paintColor.night,
    fontFamily: site.sans,
    "--footer-gutter": {
      default: "56px",
      "@media (max-width: 1024px)": "32px",
      [media.phone]: "20px",
    },
  },
  frame: {
    boxSizing: "border-box",
    maxWidth: "calc(1440px + var(--footer-gutter) * 2)",
    marginInline: "auto",
    paddingInline: "var(--footer-gutter)",
    paddingTop: { default: "72px", [media.phone]: "56px" },
    paddingBottom: { default: "150px", [media.phone]: "72px" },
  },
  top: {
    display: "grid",
    gridTemplateColumns: "repeat(12,1fr)",
    alignItems: "start",
    columnGap: "16px",
    rowGap: { default: "40px", [media.tablet]: "64px" },
  },
  cta: {
    gridColumn: { default: "1/8", [media.tablet]: "1/-1" },
    display: "flex",
    flexDirection: "column",
    alignItems: "flex-start",
    gap: "28px",
  },
  heading: {
    fontSize: "clamp(34px,4.4vw,64px)",
    lineHeight: 1.02,
    letterSpacing: "-0.04em",
    fontWeight: 800,
    textWrap: "balance",
  },
  em: {
    fontFamily: site.serif,
    fontStyle: "italic",
    fontWeight: 500,
    letterSpacing: "-0.02em",
    color: paintColor.lavender,
  },
  it: { textTransform: "none", color: paintColor.peach },
  button: {
    position: "relative",
    display: "inline-flex",
    alignItems: "stretch",
    gap: "8px",
    flex: "none",
    height: "52px",
    color: paintColor.night,
    fontSize: "17px",
    fontWeight: 650,
    lineHeight: 1.35,
    transitionProperty: "scale",
    transitionDuration: "0.25s",
    transitionTimingFunction: {
      default: "cubic-bezier(0.55,0.085,0.68,0.53)",
      ":active": "cubic-bezier(0.25,0.46,0.45,0.94)",
    },
    scale: { default: "1", ":active": "0.98" },
    "::before": { content: '""', position: "absolute", inset: "-20px" },
  },
  fill: {
    position: "absolute",
    top: 0,
    bottom: 0,
    left: 0,
    width: "calc(100% - 70px)",
    borderRadius: "60px",
    backgroundColor: paintColor.cream,
    pointerEvents: "none",
    transitionProperty: "width",
    transitionDuration: "0.33s",
    transitionTimingFunction: "cubic-bezier(0.86,0,0.07,1)",
  },
  full: { width: "100%" },
  label: {
    position: "relative",
    left: 0,
    display: "flex",
    alignItems: "center",
    paddingInline: "24px",
    whiteSpace: "nowrap",
    transitionProperty: "left",
    transitionDuration: "0.44s",
    transitionTimingFunction: spring,
  },
  shift: { left: "4px" },
  arrow: {
    position: "relative",
    zIndex: 1,
    display: "flex",
    flex: "none",
    overflow: "hidden",
    width: "62px",
    margin: 0,
    borderRadius: "48px",
    color: paintColor.white,
    backgroundColor: paintColor.copper,
    transitionProperty: "margin, border-radius",
    transitionDuration: "0.44s",
    transitionTimingFunction: spring,
  },
  move: { margin: "4px 4px 4px -4px", borderRadius: "60px" },
  icon: {
    position: "relative",
    display: "grid",
    placeItems: "center",
    width: "100%",
    transitionProperty: "transform",
    transitionDuration: "0.66s",
    transitionTimingFunction: "cubic-bezier(0.77,0,0.175,1)",
  },
  ghost: { position: "absolute", top: 0, right: "calc(100% + 12px)", height: "100%" },
  roll: { transform: "translateX(calc(100% + 12px))" },
  menu: {
    "--footer-size": {
      default: "28px",
      "@media (max-width: 1279px)": "26px",
      [media.phone]: "24px",
    },
    gridColumn: { default: "9/13", "@media (max-width: 1200px)": "8/13", [media.tablet]: "1/-1" },
    display: "grid",
    gridTemplateColumns: { default: "5fr 3fr", [media.tablet]: "1fr 1fr" },
    columnGap: "16px",
  },
  list: { justifySelf: "start", margin: "-6px 0", padding: 0, listStyleType: "none" },
  link: {
    display: "block",
    position: "relative",
    paddingBlock: "6px",
    fontSize: "var(--footer-size)",
    lineHeight: 1.15,
    outline: "none",
  },
  dash: {
    position: "absolute",
    top: "50%",
    left: 0,
    width: "0.45em",
    height: "2px",
    backgroundColor: "currentColor",
    transform: "translateY(-50%) scaleX(0)",
    transformOrigin: "left center",
    transitionProperty: "transform",
    transitionDuration: "500ms",
    transitionTimingFunction: "cubic-bezier(0.19,1,0.22,1)",
  },
  smallDash: { top: "calc(50% + 2.88px)", height: "1px" },
  on: { transform: "translateY(-50%) scaleX(1)" },
  name: {
    display: "inline-block",
    borderRadius: "2px",
    transitionProperty: "transform, opacity",
    transitionDuration: "500ms,200ms",
    transitionTimingFunction: "cubic-bezier(0.19,1,0.22,1),ease",
  },
  small: { fontSize: "calc(var(--footer-size) - 8px)", lineHeight: 1 },
  slide: { transform: "translateX(calc(var(--footer-size) * 0.7))" },
  dim: { opacity: 0.4 },
  focus: { outline: "1px solid currentColor", outlineOffset: "4px" },
  closing: {
    paddingBottom: { default: "40px", "@media (max-width: 1024px)": "24px", [media.phone]: "16px" },
  },
  marquee: {
    position: "relative",
    display: "block",
    overflow: "hidden",
    paddingTop: "0.06em",
    fontSize: {
      default: "11vw",
      "@media (max-width: 991px)": "15vw",
      "@media (max-width: 767px)": "20vw",
    },
    lineHeight: 0.9,
    whiteSpace: "nowrap",
    textTransform: "uppercase",
    userSelect: "none",
    fontWeight: 850,
    letterSpacing: "-0.04em",
  },
  track: { display: "flex", width: "max-content", willChange: "transform" },
  copy: {
    display: "flex",
    flex: "none",
    alignItems: "center",
    gap: "0.24em",
    paddingRight: "0.24em",
  },
  mask: { display: "block", overflow: "hidden", margin: "-0.15em -0.06em" },
  word: { display: "block", padding: "0.15em 0.06em", willChange: "transform" },
  image: {
    display: "inline-block",
    verticalAlign: "baseline",
    width: "auto",
    maxWidth: "none",
    height: "1cap",
    aspectRatio: "16/10",
    objectFit: "cover",
    borderRadius: "0.1em",
  },
});
