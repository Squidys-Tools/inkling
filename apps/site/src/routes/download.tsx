import * as stylex from "@stylexjs/stylex";
import { downloadColor as d, paintColor as c } from "../tokens.stylex.ts";
import { ArrowUpRightIcon, CheckIcon, CopyIcon, DownloadIcon, Icon } from "inkling-ui/icons";
import { base } from "../landing/shared.ts";
import { createFileRoute } from "@tanstack/react-router";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import releaseChannels from "virtual:latest-release";
import { Faq } from "../landing/Faq.tsx";
import { media, site } from "../landing/site.stylex.ts";
import { type } from "../landing/type.ts";
import { repository } from "../layout/links.ts";
import { seo } from "../layout/seo.ts";
import { LiveBlot, pose } from "../pages/LiveBlot.tsx";
import { dissolve, pageStyles } from "../pages/PageTop.tsx";
import { useTextReveal } from "../pages/motion.ts";
import { usePlatform } from "../parts/platform.ts";
import { original, pictureSource } from "../media.ts";

export const Route = createFileRoute("/download")({
  head: () =>
    seo({
      title: "Download inkling",
      description:
        "Download inkling for Windows, Linux or an Apple silicon Mac. Free and open source.",
      path: "/download",
    }),
  component: Download,
});

const downloadBase = "https://dl.getinkling.dev";

type ChannelKey = "stable" | "beta";

const CHANNELS: Record<
  ChannelKey,
  {
    label: string;
    pathPrefix: "latest" | "nightly";
    brewCommand: string;
  }
> = {
  stable: {
    label: "Stable",
    pathPrefix: "latest",
    brewCommand: "brew install --cask getinkling/tap/inkling",
  },
  beta: {
    label: "Beta",
    pathPrefix: "nightly",
    brewCommand: "brew install --cask getinkling/tap/inkling-nightly",
  },
};

const builds = [
  {
    key: "windows",
    tab: "Windows",
    file: ".exe",
    fallbackSegment: "windows",
    target: "Windows · x64",
    art: "ridges",
    pose: pose.attentive,
  },
  {
    key: "mac",
    tab: "Mac",
    file: ".dmg",
    fallbackSegment: "macos",
    target: "macOS · Apple silicon",
    art: "oaks",
    pose: pose.curious,
  },
  {
    key: "appImage",
    tab: "Linux",
    file: ".AppImage",
    fallbackSegment: "linux",
    target: "Linux · x86_64 AppImage",
    art: "sky",
    pose: pose.calm,
  },
] as const;

const releases = `${repository}/releases`;

function formatReleaseDate(published: string | undefined): string | null {
  if (!published) return null;
  const date = new Date(published);
  if (Number.isNaN(date.getTime())) return null;
  return date.toLocaleDateString("en-US", {
    month: "short",
    day: "numeric",
    year: "numeric",
    timeZone: "UTC",
  });
}

function formatVersionLabel(version: string, channel: ChannelKey): string {
  if (/^\d/u.test(version)) {
    return `v${version}`;
  }
  return channel === "beta" ? "Nightly" : version;
}

const subscribe = () => () => {};

function Download() {
  const ref = useRef<HTMLElement>(null);
  useTextReveal(ref);
  const platform = usePlatform();
  const tablet = useSyncExternalStore(
    subscribe,
    () => navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1,
    () => false,
  );
  const [channel, setChannel] = useState<ChannelKey>(releaseChannels.defaultChannel);
  const [pick, select] = useState<number>();
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 1800);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const channelSpec = CHANNELS[channel];
  const activeRelease = releaseChannels[channel];
  const day = formatReleaseDate(activeRelease?.published);

  const index =
    pick ?? (!platform || tablet ? -1 : platform === "win32" ? 0 : platform === "darwin" ? 1 : 2);
  const selected = builds[index];
  const asset = selected && activeRelease?.[selected.key];
  const mb = selected && activeRelease?.megabytes[selected.key];
  const fallbackHref = selected
    ? `${downloadBase}/${channelSpec.pathPrefix}/${selected.fallbackSegment}`
    : `${downloadBase}/${channelSpec.pathPrefix}/`;

  const toggleChannel = () => {
    setChannel(channel === "stable" ? "beta" : "stable");
    setCopied(false);
  };

  const copyBrewCommand = () => {
    void navigator.clipboard?.writeText(channelSpec.brewCommand).then(
      () => setCopied(true),
      () => setCopied(false),
    );
  };

  return (
    <main id="main" tabIndex={-1} ref={ref} {...stylex.props(pageStyles.main)}>
      <header
        {...dissolve}
        data-st-fill-color={c.paper}
        data-st-height="min(8svh, 92px)"
        {...stylex.props(pageStyles.dark, s.head)}
      >
        <div aria-hidden="true" {...stylex.props(s.fill, s.art)}>
          {builds.map((build) => (
            <picture key={build.key}>
              <source
                media="(max-aspect-ratio: 3/4)"
                {...pictureSource(`art/${build.art}-portrait`, "100vh")}
              />
              <img
                {...stylex.props(
                  s.fill,
                  s.image,
                  build.key === (selected?.key ?? "appImage") && s.active,
                )}
                src={original(`art/${build.art}`)}
                alt=""
                fetchPriority={build.key === "appImage" ? undefined : "low"}
              />
            </picture>
          ))}
        </div>
        <div {...stylex.props(s.intro)}>
          <LiveBlot pose={selected?.pose ?? pose.calm} size={158} follow style={[s.rise, s.blot]} />
          <h1 data-reveal-03="" {...stylex.props(s.title)}>
            Get <em {...stylex.props(type.accent, s.accent)}>inkling.</em>
          </h1>
          <p {...stylex.props(s.meta)}>
            Free and open source ·{" "}
            <a
              href={
                activeRelease?.tag
                  ? `${releases}/tag/${encodeURIComponent(activeRelease.tag)}`
                  : releases
              }
              target="_blank"
              rel="noreferrer"
              {...stylex.props(s.metaLink)}
            >
              {activeRelease
                ? `${formatVersionLabel(activeRelease.version, channel)}${day ? `, ${day}` : ""}`
                : channel === "beta"
                  ? "Nightly builds"
                  : "Stable releases"}
            </a>
          </p>
          <div
            role="radiogroup"
            aria-label="Choose your installer"
            {...stylex.props(s.rise, s.chooser)}
          >
            <span
              aria-hidden="true"
              {...stylex.props(s.slider, s.slot(Math.max(0, index)), !selected && s.hidden)}
            />
            {builds.map((build, i) => (
              <label key={build.key} {...stylex.props(s.label, index === i && s.checked)}>
                <input
                  type="radio"
                  name="installer"
                  checked={index === i}
                  value={build.key}
                  onChange={() => select(i)}
                  {...stylex.props(s.fill, s.input)}
                />
                {build.tab}
              </label>
            ))}
          </div>
          <div aria-live="polite" {...stylex.props(s.rise, s.info)}>
            {selected ? (
              <>
                <a
                  href={asset ?? fallbackHref}
                  {...stylex.props(
                    stylex.defaultMarker(),
                    pageStyles.button,
                    pageStyles.paperButton,
                    s.button,
                  )}
                >
                  <Icon
                    icon={DownloadIcon}
                    size={16}
                    strokeWidth={2.7}
                    aria-hidden="true"
                    {...stylex.props(s.arrow)}
                  />
                  <span key={`${channel}-${selected.key}`} {...stylex.props(s.change, s.clip)}>
                    <span {...stylex.props(s.roll)}>
                      {asset
                        ? `Download ${selected.file}${mb ? ` · ${mb} MB` : ""}`
                        : `Download for ${selected.tab}`}
                    </span>
                  </span>
                </a>
                <p key={`${channel}-${selected.key}-meta`} {...stylex.props(s.change, s.target)}>
                  {selected.target}
                </p>
              </>
            ) : (
              <p {...stylex.props(s.change, s.target)}>Choose a build for your computer.</p>
            )}
          </div>
          {selected?.key === "mac" && (
            <div {...stylex.props(s.rise, s.brewBox)}>
              <code {...stylex.props(s.brewCode)}>{channelSpec.brewCommand}</code>
              <button
                type="button"
                onClick={copyBrewCommand}
                aria-label="Copy Homebrew install command"
                {...stylex.props(s.brewCopy)}
              >
                <Icon icon={copied ? CheckIcon : CopyIcon} size={13} aria-hidden="true" />
                <span>{copied ? "Copied" : "Copy"}</span>
              </button>
            </div>
          )}
          <div {...stylex.props(s.rise, s.more)}>
            <button
              type="button"
              onClick={toggleChannel}
              aria-label="Switch release channel"
              {...stylex.props(base.button, s.channelSwitch)}
            >
              {channel === "beta" ? "Switch to stable" : "Try beta builds"}
            </button>
            <a href="/changelog" {...stylex.props(s.link)}>
              What’s new
            </a>
            <a href={releases} target="_blank" rel="noreferrer" {...stylex.props(s.link)}>
              <span>All releases</span>
              <Icon icon={ArrowUpRightIcon} size={13} strokeWidth={2.4} aria-hidden="true" />
            </a>
          </div>
        </div>
      </header>
      <Faq />
    </main>
  );
}

const small = "@media (max-width: 540px)";
const short = "@media (max-height: 760px)";
const rise = stylex.keyframes({ from: { opacity: 0, transform: "translateY(26px)" } });
const change = stylex.keyframes({ from: { opacity: 0, transform: "translateY(6px)" } });
const drop = stylex.keyframes({
  "45%": { transform: "translateY(150%)", opacity: 0 },
  "46%": { transform: "translateY(-150%)", opacity: 0 },
  "100%": { transform: "none", opacity: 1 },
});

const s = stylex.create({
  head: { position: "relative", isolation: "isolate" },
  fill: { position: "absolute", inset: 0, width: "100%", height: "100%" },
  art: {
    zIndex: -1,
    overflow: "hidden",
    pointerEvents: "none",
    isolation: "isolate",
    "::after": { content: "''", position: "absolute", inset: 0, backgroundImage: d.shade },
  },
  image: {
    objectFit: "cover",
    opacity: 0,
    transform: "scale(1.065)",
    mixBlendMode: "plus-lighter",
    transition: {
      default: `opacity .58s ease-in-out, transform .95s ${site.ease}`,
      [media.reduced]: "none",
    },
  },
  active: { opacity: 1, transform: "scale(1)" },
  intro: {
    boxSizing: "border-box",
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    flexDirection: "column",
    minHeight: "100svh",
    paddingTop: "max(100px, 11svh)",
    paddingInline: "16px",
    paddingBottom: "max(86px, 11svh)",
  },
  rise: {
    animationName: { default: rise, [media.reduced]: "none" },
    animationDuration: ".8s",
    animationTimingFunction: site.ease,
    animationFillMode: "both",
  },
  blot: {
    marginBottom: "clamp(8px, 1.5svh, 21px)",
    filter: `drop-shadow(0 12px 24px ${d.blotShadow})`,
    width: { default: "clamp(82px, 15svh, 158px)", [short]: "84px" },
    height: { default: "clamp(82px, 15svh, 158px)", [short]: "84px" },
  },
  title: {
    marginBlock: 0,
    marginInline: 0,
    fontSize: "min(12.7vw, 14.5svh, 142px)",
    letterSpacing: "-.056em",
    lineHeight: 1.02,
    fontWeight: 850,
    textShadow: `0 8px 42px ${d.titleShadow}`,
  },
  accent: { color: c.peach },
  meta: {
    fontWeight: 500,
    fontSize: "clamp(13px, 1.25vw, 16px)",
    lineHeight: 1.45,
    marginTop: "16px",
    marginInline: 0,
    marginBottom: "clamp(22px, 4svh, 46px)",
    textShadow: `0 2px 12px ${d.metaShadow}`,
    textWrap: "balance",
  },
  metaLink: {
    color: "inherit",
    textUnderlineOffset: "4px",
    textDecorationColor: { default: c.peach, ":hover": "currentColor" },
    transitionProperty: "text-decoration-color",
    transitionDuration: ".2s",
    borderRadius: "4px",
    outline: { default: "none", ":focus-visible": `2px solid ${c.peach}` },
    outlineOffset: "3px",
  },
  chooser: {
    boxSizing: "border-box",
    width: "min(370px, 100%)",
    display: "grid",
    gridTemplateColumns: "repeat(3,minmax(0,1fr))",
    borderRadius: "50px",
    paddingBlock: "5px",
    paddingInline: "5px",
    position: "relative",
    backgroundColor: d.chooser,
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.cream30,
    backdropFilter: "blur(14px)",
  },
  slider: {
    position: "absolute",
    top: "5px",
    bottom: "5px",
    left: "5px",
    width: "calc((100% - 10px)/3)",
    borderRadius: "110px",
    backgroundColor: c.cream,
    transition: {
      default: "transform .5s cubic-bezier(.77,0,.175,1), opacity .3s",
      [media.reduced]: "none",
    },
  },
  slot: (index: number) => ({ transform: `translateX(${index * 100}%)` }),
  hidden: { opacity: 0, transition: "none" },
  label: {
    position: "relative",
    display: "grid",
    placeItems: "center",
    minHeight: "44px",
    color: c.cream,
    fontWeight: 600,
    fontSize: { default: "14px", [small]: "clamp(12px, 3.3vw, 14px)" },
    cursor: "pointer",
    transition: { default: "color .18s .12s", [media.reduced]: "none" },
    borderRadius: "99px",
    outline: { default: null, ":has(:focus-visible)": `2px solid ${c.peach}` },
    outlineOffset: "2px",
  },
  checked: { color: c.ink },
  input: { opacity: 0, marginBlock: 0, marginInline: 0, cursor: "pointer" },
  info: {
    display: "flex",
    flexDirection: "column",
    alignItems: "center",
    marginTop: "clamp(18px, 3svh, 30px)",
    minHeight: "94px",
    animationDelay: ".1s",
  },
  button: {
    minWidth: "238px",
    justifyContent: "center",
    gap: "11px",
    paddingInline: "32px",
    height: "58px",
    fontSize: "16.5px",
    boxShadow: `0 18px 40px -12px ${d.buttonShadow}`,
    overflow: "hidden",
  },
  arrow: {
    animationName: {
      default: null,
      [stylex.when.ancestor(":hover")]: drop,
      [media.reduced]: "none",
    },
    animationDuration: ".48s",
    animationTimingFunction: site.ease,
  },
  clip: { display: "inline-block", overflow: "hidden", lineHeight: 1.3 },
  roll: {
    display: "block",
    textShadow: "0 -2em currentColor",
    transform: { default: null, [stylex.when.ancestor(":hover")]: "translateY(2em)" },
    transitionProperty: "transform",
    transitionDuration: { default: ".32s", [media.reduced]: "none" },
    transitionTimingFunction: site.ease,
  },
  target: {
    marginTop: "12px",
    marginInline: 0,
    marginBottom: 0,
    fontFamily: site.mono,
    fontSize: "12.5px",
    color: c.cream72,
    textShadow: `0 2px 10px ${d.metaShadow}`,
  },
  brewBox: {
    marginTop: "12px",
    width: "min(450px, 100%)",
    boxSizing: "border-box",
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: "10px",
    paddingBlock: "7px",
    paddingRight: "8px",
    paddingLeft: "14px",
    borderRadius: "12px",
    backgroundColor: d.chooser,
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.cream30,
    backdropFilter: "blur(14px)",
    animationDelay: ".14s",
  },
  brewCode: {
    fontFamily: site.mono,
    fontSize: { default: "12.5px", [small]: "11px" },
    color: c.cream,
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
  },
  brewCopy: {
    appearance: "none",
    flexShrink: 0,
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    paddingBlock: "6px",
    paddingInline: "11px",
    borderRadius: "8px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: c.cream30,
    backgroundColor: { default: "transparent", ":hover": c.cream },
    color: { default: c.cream, ":hover": c.ink },
    fontFamily: site.sans,
    fontWeight: 600,
    fontSize: "12px",
    lineHeight: 1,
    cursor: "pointer",
    transition: { default: "background-color .18s, color .18s", [media.reduced]: "none" },
    outline: { default: "none", ":focus-visible": `2px solid ${c.peach}` },
    outlineOffset: "2px",
  },
  change: {
    animationName: { default: change, [media.reduced]: "none" },
    animationDuration: ".28s",
    animationTimingFunction: site.ease,
    animationFillMode: "both",
  },
  more: {
    display: "flex",
    // Wrapped rows sit closer than the links do side by side.
    rowGap: "12px",
    columnGap: "24px",
    flexWrap: "wrap",
    justifyContent: "center",
    alignItems: "center",
    marginTop: "24px",
    animationDelay: ".18s",
  },
  // base.button already resets the native button chrome.
  channelSwitch: {
    fontFamily: site.sans,
    color: { default: c.peach, ":hover": c.cream },
    fontSize: "14px",
    fontWeight: 550,
    lineHeight: 1.4,
    cursor: "pointer",
    textDecoration: "underline",
    textUnderlineOffset: "5px",
    textDecorationColor: { default: c.cream30, ":hover": "currentColor" },
    textShadow: `0 2px 10px ${d.metaShadow}`,
    outline: { default: "none", ":focus-visible": `2px solid ${c.peach}` },
    outlineOffset: "4px",
    borderRadius: "4px",
  },
  link: {
    display: "inline-flex",
    alignItems: "center",
    gap: "4px",
    color: { default: c.cream72, ":hover": c.cream },
    fontSize: "14px",
    fontWeight: 500,
    lineHeight: 1.4,
    textUnderlineOffset: "5px",
    textDecorationColor: { default: c.cream30, ":hover": "currentColor" },
    textShadow: `0 2px 10px ${d.metaShadow}`,
    transitionProperty: "color, text-decoration-color",
    transitionDuration: ".2s",
    borderRadius: "4px",
    outline: { default: "none", ":focus-visible": `2px solid ${c.peach}` },
    outlineOffset: "4px",
  },
});
