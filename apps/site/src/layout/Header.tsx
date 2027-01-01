import * as stylex from "@stylexjs/stylex";
import { paintColor as c } from "../tokens.stylex.ts";
import { ArrowUpRightIcon, ChevronDownIcon, Icon } from "inkling-ui/icons";
import { useEffect, useRef, useState } from "react";
import { LiveBlot, pose } from "../pages/LiveBlot.tsx";
import { base } from "../landing/shared.ts";
import { media, site } from "../landing/site.stylex.ts";
import { useMediaQuery } from "../landing/environment.ts";
import { Flyout, Highlight } from "./Flyout.tsx";
import { isGatedCloudPath, useCloudPagesEnabled } from "../cloudGate.ts";
import { repository } from "./links.ts";
import { picture } from "../media.ts";

const groups = ["Product", "Resources"] as const;
type Group = (typeof groups)[number];
type Entry = { name: string; href: string; detail?: string; image?: string; external?: boolean };
const links: Record<Group, Entry[]> = {
  Product: [
    {
      name: "The library",
      href: "/#library",
      detail: "Everything you keep, shown as what it is.",
      image: "app/library",
    },
    {
      name: "Search",
      href: "/#find",
      detail: "Describe it and it comes back.",
      image: "app/searchkyoto",
    },
    {
      name: "Reader",
      href: "/#reader",
      detail: "Saved articles without the clutter.",
      image: "app/reader",
    },
    {
      name: "Piles & Trails",
      href: "/#spaces",
      detail: "Collections that can fill themselves.",
      image: "app/kyotospace",
    },
    {
      name: "Live demo",
      href: "/#try",
      detail: "Try the sample library right in your browser.",
      image: "app/library",
    },
  ],
  Resources: [
    { name: "What’s new", href: "/changelog" },
    { name: "Security", href: "/security" },
    { name: "Meet the blot", href: "/about" },
    { name: "Legal", href: "/legal" },
    { name: "GitHub", href: repository, external: true },
    { name: "Report a bug", href: `${repository}/issues/new/choose`, external: true },
  ],
};

// The bar in reading order: two menus, and the pages that need no menu between them.
const bar: ({ group: Group } | { name: string; href: string })[] = [
  { group: "Product" },
  { name: "Cloud", href: "/cloud" },
  { name: "Pricing", href: "/pricing" },
  { group: "Resources" },
  { name: "Download", href: "/download" },
];

function Menu({
  group,
  close,
  cloudPages,
}: {
  group: Group;
  close: () => void;
  cloudPages: boolean;
}) {
  const [preview, setPreview] = useState(0);
  const [hot, setHot] = useState<number | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const product = group === "Product";
  return (
    <div id={`menu-${group}`} {...stylex.props(s.menu, product && s.product)}>
      <div
        ref={list}
        onPointerLeave={() => setHot(null)}
        onBlur={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget)) setHot(null);
        }}
        {...stylex.props(s.entries)}
      >
        <Highlight target={hot ?? (product ? preview : null)} list={list} />
        {links[group]
          .filter((entry) => cloudPages || !isGatedCloudPath(entry.href))
          .map((entry, i) => (
            <a
              key={entry.href}
              href={entry.href}
              target={entry.external ? "_blank" : undefined}
              rel={entry.external ? "noreferrer" : undefined}
              onClick={close}
              onPointerEnter={() => {
                setPreview(i);
                setHot(i);
              }}
              onFocus={() => {
                setPreview(i);
                setHot(i);
              }}
              {...stylex.props(base.link, base.focus, s.entry)}
            >
              <span {...stylex.props(s.name)}>
                <span>{entry.name}</span>
                {entry.external && (
                  <Icon icon={ArrowUpRightIcon} size={13} strokeWidth={2.4} aria-hidden="true" />
                )}
              </span>
              {entry.detail && <span {...stylex.props(s.detail)}>{entry.detail}</span>}
            </a>
          ))}
      </div>
      {product && (
        <div {...stylex.props(s.preview)}>
          {links.Product.map((entry, i) => (
            <img
              alt=""
              key={entry.href}
              // The preview panel is the 660px flyout less its 220px column of links.
              {...picture(entry.image!, "420px")}
              {...stylex.props(s.picture, i === preview && s.show)}
            />
          ))}
        </div>
      )}
    </div>
  );
}

export function Header() {
  const cloudPages = useCloudPagesEnabled();
  const mobile = useMediaQuery("(max-width: 900px)");
  const [open, setOpen] = useState(false);
  const [group, setGroup] = useState<Group | null>(null);
  const [slim, setSlim] = useState(false);
  const root = useRef<HTMLElement>(null);
  const toggle = useRef<HTMLButtonElement>(null);
  const navRef = useRef<HTMLElement>(null);
  const delay = useRef(0);
  const close = () => {
    window.clearTimeout(delay.current);
    setGroup(null);
    setOpen(false);
  };
  useEffect(() => {
    const scroll = () => setSlim(window.scrollY > 130);
    const outside = (e: Event) => {
      if (e.target instanceof Node && !root.current?.contains(e.target)) {
        setGroup(null);
        setOpen(false);
      }
    };
    const reset = () => {
      setGroup(null);
      setOpen(false);
    };
    const control = new AbortController();
    const options = { signal: control.signal };
    scroll();
    window.addEventListener("scroll", scroll, { ...options, passive: true });
    document.addEventListener("focusin", outside, options);
    document.addEventListener("pointerdown", outside, options);
    window.addEventListener("popstate", reset, options);
    window.matchMedia("(max-width: 900px)").addEventListener("change", reset, options);
    return () => {
      control.abort();
      window.clearTimeout(delay.current);
    };
  }, []);
  const visible = mobile && open;
  return (
    <>
      {visible && <div aria-hidden="true" {...stylex.props(s.dim)} />}
      <header
        ref={root}
        {...stylex.props(s.header)}
        onKeyDownCapture={(e) => {
          if (e.key !== "Escape") return;
          const trigger = mobile
            ? toggle.current
            : root.current?.querySelector<HTMLButtonElement>("[data-flyout][aria-expanded=true]");
          close();
          trigger?.focus();
        }}
      >
        <div {...stylex.props(s.shell, slim && s.slim, visible && s.expanded)}>
          <div {...stylex.props(s.bar, (slim || mobile) && s.glass)} />
          <a
            href="/"
            aria-label="inkling home"
            onClick={close}
            {...stylex.props(base.link, base.focus, s.logo)}
          >
            <LiveBlot pose={pose.calm} size={30} tone="cream" />
            inkling
          </a>
          <button
            ref={toggle}
            type="button"
            aria-expanded={visible}
            aria-controls="navigation"
            aria-label={visible ? "Close menu" : "Open menu"}
            onClick={() => {
              setOpen(!open);
              setGroup(null);
            }}
            {...stylex.props(base.button, base.focus, s.toggle)}
          >
            <span {...stylex.props(s.stroke, visible && s.first)} />
            <span {...stylex.props(s.stroke, visible && s.last)} />
          </button>
          <nav
            ref={navRef}
            id="navigation"
            aria-label="Main navigation"
            data-lenis-prevent=""
            {...stylex.props(s.nav, visible && s.open)}
            onPointerLeave={() => {
              if (!mobile) delay.current = window.setTimeout(() => setGroup(null), 160);
            }}
            onPointerEnter={() => window.clearTimeout(delay.current)}
          >
            {bar
              .filter((slot) => "group" in slot || cloudPages || !isGatedCloudPath(slot.href))
              .map((slot) => {
                if (!("group" in slot)) {
                  return (
                    <a
                      key={slot.href}
                      href={slot.href}
                      onPointerEnter={() => setGroup(null)}
                      onClick={close}
                      {...stylex.props(base.link, base.focus, s.item)}
                    >
                      {slot.name}
                    </a>
                  );
                }
                const name = slot.group;
                return (
                  <div
                    key={name}
                    onPointerEnter={(e) => {
                      if (!mobile && e.pointerType === "mouse") setGroup(name);
                    }}
                  >
                    <button
                      type="button"
                      data-flyout={name}
                      aria-expanded={group === name}
                      aria-controls={group === name ? `menu-${name}` : undefined}
                      onClick={(e) => {
                        if (
                          mobile ||
                          !e.detail ||
                          group !== name ||
                          (e.nativeEvent instanceof PointerEvent &&
                            e.nativeEvent.pointerType === "touch")
                        )
                          setGroup(group === name ? null : name);
                      }}
                      onKeyDown={(e) => {
                        if (e.key === "ArrowDown") {
                          e.preventDefault();
                          setGroup(name);
                          requestAnimationFrame(() =>
                            document.querySelector<HTMLAnchorElement>(`#menu-${name} a`)?.focus(),
                          );
                        }
                      }}
                      {...stylex.props(base.button, base.focus, s.item, group === name && s.active)}
                    >
                      {name}
                      <Icon
                        icon={ChevronDownIcon}
                        size={9}
                        strokeWidth={4}
                        aria-hidden="true"
                        {...stylex.props(s.chevron, group === name && s.up)}
                      />
                    </button>
                    {mobile && group === name && (
                      <Menu group={name} close={close} cloudPages={cloudPages} />
                    )}
                  </div>
                );
              })}
            <Flyout
              group={mobile ? null : group}
              order={groups}
              nav={navRef}
              render={(name) => <Menu group={name} close={close} cloudPages={cloudPages} />}
            />
          </nav>
          <div {...stylex.props(s.actions)}>
            {cloudPages && (
              <a
                href="/cloud"
                onClick={close}
                tabIndex={slim && !mobile ? -1 : undefined}
                aria-hidden={slim && !mobile ? true : undefined}
                {...stylex.props(base.link, base.focus, s.cloud, slim && s.tucked)}
              >
                Cloud
              </a>
            )}
            <a href="/download" onClick={close} {...stylex.props(base.link, base.focus, s.cta)}>
              Get inkling
            </a>
          </div>
        </div>
      </header>
    </>
  );
}
const enter = stylex.keyframes({ from: { opacity: 0, transform: "translateY(-8px) scale(.98)" } });
const s = stylex.create({
  header: {
    position: "fixed",
    zIndex: 200,
    top: "16px",
    left: "16px",
    right: "16px",
    display: "flex",
    justifyContent: "center",
    color: c.cream,
    fontFamily: site.sans,
    fontSize: "15px",
    pointerEvents: "none",
  },
  dim: { position: "fixed", inset: 0, backgroundColor: c.dim, zIndex: 150 },
  shell: {
    position: "relative",
    isolation: "isolate",
    display: "grid",
    gridTemplateColumns: { default: "1fr auto 1fr", [media.tablet]: "1fr auto auto" },
    alignItems: "center",
    boxSizing: "border-box",
    width: "100%",
    maxWidth: "1024px",
    minHeight: { default: "44px", [media.tablet]: "48px" },
    paddingBlock: "6px",
    paddingRight: { default: "6px", [media.tablet]: "10px" },
    paddingLeft: { default: "18px", [media.tablet]: "16px" },
    transitionProperty: "max-width",
    transitionDuration: { default: ".8s", [media.reduced]: "0s" },
    transitionTimingFunction: site.ease,
    pointerEvents: "auto",
  },
  slim: { maxWidth: "740px" },
  expanded: { gridTemplateRows: "36px auto" },
  bar: {
    position: "absolute",
    inset: 0,
    zIndex: -1,
    borderRadius: "28px",
    backgroundColor: c.bar,
    backdropFilter: "blur(16px) saturate(1.4)",
    boxShadow: `inset 0 0 0 1px ${c.cream10}, 0 12px 30px -14px ${c.black50}`,
    opacity: 0,
    transitionProperty: "opacity",
    transitionDuration: ".35s",
  },
  glass: { opacity: 1 },
  logo: {
    display: "flex",
    alignItems: "center",
    gap: "8px",
    justifySelf: "start",
    fontSize: "19px",
    letterSpacing: "-.04em",
    fontWeight: 800,
    height: "22px",
    borderRadius: "6px",
  },
  // The two buttons share the bar's inner radius: 32px tall in a 44px bar with 6px around them.
  actions: {
    gridColumn: { default: "3", [media.tablet]: "2" },
    gridRow: "1",
    justifySelf: "end",
    display: "flex",
    alignItems: "center",
    marginRight: { default: 0, [media.tablet]: "8px" },
  },
  // Quieter than the cream button and drawn like the bar's own links, so it reads as part of it.
  cloud: {
    display: { default: "inline-flex", [media.phone]: "none" },
    alignItems: "center",
    boxSizing: "border-box",
    height: "32px",
    maxWidth: "96px",
    overflow: "hidden",
    whiteSpace: "nowrap",
    lineHeight: 1,
    paddingInline: { default: "14px", [media.tablet]: "12px" },
    marginRight: "4px",
    borderRadius: "999px",
    color: { default: c.cream84, ":hover": c.cream },
    backgroundColor: { default: "transparent", ":hover": c.cream07 },
    fontSize: { default: "13.5px", [media.tablet]: "13px" },
    fontWeight: 600,
    opacity: 1,
    transitionProperty: "max-width, padding, margin, opacity, background-color, color",
    transitionDuration: { default: ".8s, .8s, .8s, .3s, .2s, .2s", [media.reduced]: "0s" },
    transitionTimingFunction: site.ease,
  },
  // Once the bar slims down, Cloud already sits in the middle, so this one folds away.
  tucked: {
    maxWidth: { default: 0, [media.tablet]: "96px" },
    paddingInline: { default: 0, [media.tablet]: "12px" },
    marginRight: { default: 0, [media.tablet]: "4px" },
    opacity: { default: 0, [media.tablet]: 1 },
    pointerEvents: { default: "none", [media.tablet]: "auto" },
  },
  cta: {
    display: "inline-flex",
    alignItems: "center",
    justifyContent: "center",
    height: "32px",
    lineHeight: 1,
    whiteSpace: "nowrap",
    backgroundColor: c.cream,
    color: c.ink,
    fontSize: { default: "13.5px", [media.tablet]: "13px" },
    fontWeight: 650,
    paddingInline: { default: "16px", [media.tablet]: "13px" },
    borderRadius: "999px",
    opacity: { default: 1, ":hover": 0.88 },
    transform: { default: "none", ":active": "scale(0.97)" },
    transitionProperty: "opacity, transform",
    transitionDuration: { default: ".2s", [media.reduced]: "0s" },
  },
  toggle: {
    gridColumn: "3",
    gridRow: "1",
    width: "36px",
    height: "36px",
    display: { default: "none", [media.tablet]: "grid" },
    justifyItems: "center",
    alignContent: "center",
    rowGap: "6px",
    borderRadius: "99px",
    backgroundColor: { default: "transparent", ":hover": c.cream07 },
    transitionProperty: "background-color",
    transitionDuration: ".2s",
  },
  stroke: {
    width: "16px",
    height: "1.5px",
    backgroundColor: "currentColor",
    transitionProperty: "transform",
    transitionDuration: { default: ".35s", [media.reduced]: "0s" },
  },
  first: { transform: "translateY(3.75px) rotate(45deg)" },
  last: { transform: "translateY(-3.75px) rotate(-45deg)" },
  nav: {
    position: "relative",
    gridColumn: { default: "2", [media.tablet]: "1 / -1" },
    display: { default: "flex", [media.tablet]: "none" },
    alignItems: "center",
    paddingBlock: "3px",
    paddingInline: "11px",
  },
  open: {
    display: { default: "flex", [media.tablet]: "block" },
    paddingBlock: "14px",
    paddingInline: 0,
    maxHeight: "calc(100svh - 130px)",
    overflowY: "auto",
  },
  item: {
    display: "inline-flex",
    boxSizing: "border-box",
    width: { default: "auto", [media.tablet]: "100%" },
    alignItems: "center",
    justifyContent: "space-between",
    fontSize: { default: "15px", [media.tablet]: "20px" },
    gap: "8px",
    paddingBlock: { default: "4px", [media.tablet]: "14px" },
    paddingInline: { default: "12px", [media.tablet]: "10px" },
    borderRadius: "99px",
    backgroundColor: { default: "transparent", ":hover": c.cream07 },
    transitionProperty: "background-color",
    transitionDuration: ".2s",
  },
  active: { backgroundColor: c.cream07 },
  chevron: {
    transitionProperty: "transform",
    transitionDuration: { default: ".15s", [media.reduced]: "0s" },
  },
  up: { transform: "rotate(180deg)" },
  // On desktop the shared flyout panel draws the sheet; on a phone each menu draws its own.
  menu: {
    position: "relative",
    paddingBlock: "8px",
    paddingInline: "8px",
    boxSizing: "border-box",
    backgroundColor: { default: null, [media.tablet]: c.cream03 },
    borderRadius: { default: null, [media.tablet]: "22px" },
    boxShadow: { default: null, [media.tablet]: `inset 0 0 0 1px ${c.cream10}` },
    width: { default: "228px", [media.tablet]: "100%" },
    animationName: { default: null, [media.tablet]: enter },
    animationDuration: { default: null, [media.tablet]: ".36s", [media.reduced]: "0s" },
    animationTimingFunction: site.ease,
  },
  product: {
    width: { default: "660px", [media.tablet]: "100%" },
    display: "grid",
    gridTemplateColumns: { default: "220px 1fr", [media.tablet]: "1fr" },
    alignItems: "center",
    gap: "10px",
  },
  entries: { position: "relative", display: "grid", gap: "2px" },
  entry: {
    display: "flex",
    flexDirection: "column",
    rowGap: "6px",
    position: "relative",
    paddingBlock: "12px",
    paddingInline: "12px",
    borderRadius: "14px",
  },
  name: {
    display: "inline-flex",
    alignItems: "center",
    gap: "5px",
    fontSize: "15px",
    fontWeight: 600,
  },
  detail: { color: c.cream72, fontSize: "12px", lineHeight: 1.4 },
  // The app screenshots are 16:10; the panel keeps that shape so they show whole.
  preview: {
    position: "relative",
    overflow: "hidden",
    aspectRatio: "16 / 10",
    borderRadius: "14px",
    boxShadow: `0 0 0 1px ${c.cream10}`,
    display: { default: "block", [media.tablet]: "none" },
  },
  picture: {
    position: "absolute",
    inset: 0,
    width: "100%",
    height: "100%",
    objectFit: "cover",
    opacity: 0,
    transform: "scale(1.1)",
    transitionProperty: "opacity, transform",
    transitionDuration: "200ms,600ms",
    transitionTimingFunction: site.ease,
  },
  show: { opacity: 1, transform: "none" },
});
