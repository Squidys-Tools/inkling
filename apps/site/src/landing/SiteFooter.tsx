import * as stylex from "@stylexjs/stylex";
import { ArrowRightIcon, ArrowUpRightIcon, Icon } from "inkling-ui/icons";
import { paintColor } from "../tokens.stylex.ts";
import { useEffect, useRef, useState } from "react";
import { site, media } from "./site.stylex.ts";
import { base } from "./shared.ts";
import { isGatedCloudPath, useCloudPagesEnabled } from "../cloudGate.ts";
import { usePlatform } from "../parts/platform.ts";
import { aspect, picture } from "../media.ts";
import { repository } from "../layout/links.ts";
// The marquee pictures are one cap of the marquee's type tall (11vw, 15vw from 991px and 20vw from
// 767px) in a 16:10 box, so about 1.18 times the type size wide, and wider again when the
// painting is wider than the box.
function marqueeSizes(name: string) {
  const over = Math.max(1, aspect(name) / 1.6);
  const width = (vw: number) => `${Math.ceil(vw * 1.18 * over)}vw`;
  return `(max-width: 767px) ${width(20)}, (max-width: 991px) ${width(15)}, ${width(11)}`;
}

type Entry = { label: string; href: string; external?: boolean };
const columns: { title: string; entries: Entry[] }[] = [
  {
    title: "Product",
    entries: [
      { label: "Download", href: "/download" },
      { label: "Inkling Cloud", href: "/cloud" },
      { label: "Pricing", href: "/pricing" },
      { label: "What’s new", href: "/changelog" },
      { label: "Live demo", href: "/#try" },
    ],
  },
  {
    title: "Resources",
    entries: [
      { label: "Security", href: "/security" },
      { label: "Meet the blot", href: "/about" },
      { label: "GitHub", href: repository, external: true },
      { label: "Report a bug", href: `${repository}/issues/new/choose`, external: true },
    ],
  },
  {
    title: "Legal",
    entries: [
      { label: "Privacy Policy", href: "/legal/privacy" },
      { label: "Terms of Service", href: "/legal/terms" },
      { label: "Acceptable Use", href: "/legal/acceptable-use" },
      { label: "Copyright & Takedown", href: "/legal/copyright" },
      { label: "Billing & Refunds", href: "/legal/refunds" },
      { label: "All legal docs", href: "/legal" },
    ],
  },
];
const arrow = <Icon icon={ArrowRightIcon} size={14} strokeWidth={2.7} />;
function Column({ title, entries }: { title: string; entries: Entry[] }) {
  const [hover, setHover] = useState("");
  const [focus, setFocus] = useState("");
  const id = `footer-${title.toLowerCase()}`;
  return (
    <div {...stylex.props(s.column, title === "Legal" && s.wide)}>
      <h3 id={id} {...stylex.props(s.title)}>
        {title}
      </h3>
      <ul aria-labelledby={id} {...stylex.props(s.list)}>
        {entries.map(({ label, href, external }) => {
          const active = hover === label || focus === label;
          return (
            <li key={href}>
              <a
                href={href}
                target={external ? "_blank" : undefined}
                rel={external ? "noreferrer" : undefined}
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
                <span aria-hidden="true" {...stylex.props(s.dash, active && s.on)} />
                <span
                  {...stylex.props(
                    s.name,
                    active && s.slide,
                    hover !== "" && hover !== label && s.dim,
                    focus === label && s.focus,
                  )}
                >
                  {label}
                  {external && (
                    <Icon
                      icon={ArrowUpRightIcon}
                      size={13}
                      strokeWidth={2.4}
                      aria-hidden="true"
                      {...stylex.props(s.out)}
                    />
                  )}
                </span>
              </a>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
export function SiteFooter() {
  const ref = useRef<HTMLElement>(null);
  const platform = usePlatform();
  const cloudPages = useCloudPagesEnabled();
  const visibleColumns = columns
    .map((col) => ({
      ...col,
      entries: col.entries.filter((entry) => cloudPages || !isGatedCloudPath(entry.href)),
    }))
    .filter((col) => col.entries.length > 0);
  const [over, setOver] = useState(false);
  useEffect(() => {
    const root = ref.current?.closest<HTMLElement>("[data-footer-1]");
    if (!root) return;
    const query = matchMedia("(prefers-reduced-motion: reduce)");
    let cancelled = false;
    let undo: (() => void) | undefined;
    const sync = () => {
      undo?.();
      undo = undefined;
      if (query.matches) return;
      void import("./footerMotion.ts").then(({ footerMotion }) => {
        if (!cancelled && !query.matches) undo = footerMotion(root);
      });
    };
    sync();
    query.addEventListener("change", sync);
    return () => {
      cancelled = true;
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
            {visibleColumns.map((column) => (
              <Column key={column.title} {...column} />
            ))}
          </nav>
          <div {...stylex.props(s.base)}>
            <p {...stylex.props(base.flush, s.fine)}>© 2026 inkling · MIT Licensed</p>
            {cloudPages && (
              <div {...stylex.props(s.quiet)}>
                <a href="/legal" {...stylex.props(base.focus, s.small)}>
                  Legal
                </a>
                <a href="/security" {...stylex.props(base.focus, s.small)}>
                  Security
                </a>
              </div>
            )}
          </div>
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
    paddingBottom: { default: "64px", [media.phone]: "40px" },
  },
  top: {
    display: "grid",
    gridTemplateColumns: "repeat(12,1fr)",
    alignItems: "start",
    columnGap: "16px",
    rowGap: { default: "40px", "@media (max-width: 1200px)": "64px" },
  },
  cta: {
    gridColumn: { default: "1/6", "@media (max-width: 1200px)": "1/-1" },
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
    marginTop: 0,
    marginRight: 0,
    marginBottom: 0,
    marginLeft: 0,
    borderRadius: "48px",
    color: paintColor.white,
    backgroundColor: paintColor.copper,
    transitionProperty: "margin, border-radius",
    transitionDuration: "0.44s",
    transitionTimingFunction: spring,
  },
  move: {
    marginTop: "4px",
    marginRight: "4px",
    marginBottom: "4px",
    marginLeft: "-4px",
    borderRadius: "60px",
  },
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
  // Three columns of links set like an index: a mono label on a hairline, then the pages.
  menu: {
    "--footer-size": { default: "20px", [media.phone]: "18px" },
    gridColumn: { default: "7/13", "@media (max-width: 1200px)": "1/-1" },
    display: "grid",
    gridTemplateColumns: {
      default: "repeat(3, minmax(0, 1fr))",
      [media.phone]: "repeat(2, minmax(0, 1fr))",
    },
    columnGap: { default: "32px", [media.phone]: "20px" },
    rowGap: "48px",
  },
  column: {
    display: "flex",
    flexDirection: "column",
    gap: "18px",
    minWidth: 0,
    paddingTop: "16px",
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: paintColor.cream18,
  },
  wide: { gridColumn: { default: "auto", [media.phone]: "1 / -1" } },
  title: {
    marginBlock: 0,
    marginInline: 0,
    fontFamily: site.mono,
    fontSize: "12px",
    fontWeight: 400,
    letterSpacing: "0.14em",
    textTransform: "uppercase",
    color: paintColor.cream50,
  },
  list: {
    display: "grid",
    rowGap: "2px",
    justifyItems: "start",
    marginBlock: "-5px",
    marginInline: 0,
    paddingBlock: 0,
    paddingInline: 0,
    listStyleType: "none",
  },
  link: {
    display: "block",
    position: "relative",
    paddingBlock: "5px",
    fontSize: "var(--footer-size)",
    fontWeight: 550,
    letterSpacing: "-0.02em",
    lineHeight: 1.2,
    outline: "none",
  },
  dash: {
    position: "absolute",
    top: "50%",
    left: 0,
    width: "0.45em",
    height: "1.5px",
    backgroundColor: "currentColor",
    transform: "translateY(-50%) scaleX(0)",
    transformOrigin: "left center",
    transitionProperty: "transform",
    transitionDuration: "500ms",
    transitionTimingFunction: "cubic-bezier(0.19,1,0.22,1)",
  },
  on: { transform: "translateY(-50%) scaleX(1)" },
  name: {
    display: "inline-flex",
    alignItems: "center",
    gap: "4px",
    borderRadius: "2px",
    transitionProperty: "transform, opacity",
    transitionDuration: "500ms,200ms",
    transitionTimingFunction: "cubic-bezier(0.19,1,0.22,1),ease",
  },
  out: { color: paintColor.cream50, flex: "none" },
  slide: { transform: "translateX(calc(var(--footer-size) * 0.7))" },
  dim: { opacity: 0.4 },
  focus: { outline: "1px solid currentColor", outlineOffset: "4px" },
  // The fine print, set apart from the marquee by a hairline.
  base: {
    gridColumn: "1/-1",
    display: "flex",
    flexWrap: "wrap",
    alignItems: "baseline",
    justifyContent: "space-between",
    rowGap: "12px",
    columnGap: "24px",
    marginTop: { default: "clamp(56px, 7vw, 104px)", [media.phone]: "16px" },
    paddingTop: "20px",
    borderTopWidth: "1px",
    borderTopStyle: "solid",
    borderTopColor: paintColor.cream12,
  },
  fine: {
    fontFamily: site.mono,
    fontSize: "12px",
    letterSpacing: "0.06em",
    color: paintColor.cream50,
  },
  quiet: { display: "flex", columnGap: "22px" },
  small: {
    fontSize: "13px",
    fontWeight: 500,
    color: { default: paintColor.cream62, ":hover": paintColor.cream },
    // The underline is always laid out and only fades in, so hover never shifts the text.
    textDecorationLine: "underline",
    textDecorationColor: { default: "transparent", ":hover": "currentColor" },
    textUnderlineOffset: "4px",
    textDecorationThickness: "1px",
    borderRadius: "3px",
    transitionProperty: "color, text-decoration-color",
    transitionDuration: ".2s",
  },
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
  mask: { display: "block", overflow: "hidden", marginBlock: "-0.15em", marginInline: "-0.06em" },
  word: {
    display: "block",
    paddingBlock: "0.15em",
    paddingInline: "0.06em",
    willChange: "transform",
  },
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
