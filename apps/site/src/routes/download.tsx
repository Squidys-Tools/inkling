import * as stylex from "@stylexjs/stylex";
import { downloadColor as d, paintColor as c } from "../tokens.stylex.ts";
import { CheckIcon, CopyIcon, DownloadIcon, Icon } from "inkling-ui/icons";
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
        "Download inkling for Windows, Linux or an Apple silicon Mac. Choose Stable or Beta, or install via Homebrew.",
      path: "/download",
    }),
  component: Download,
});

const downloadBase = "https://dl.getinkling.dev";
const homebrewTapUrl = "https://github.com/getinkling/homebrew-tap";

type ChannelKey = "stable" | "beta";

const CHANNELS: ReadonlyArray<{
  key: ChannelKey;
  label: string;
  pathPrefix: "latest" | "nightly";
  brewCommand: string;
}> = [
  {
    key: "stable",
    label: "Stable",
    pathPrefix: "latest",
    brewCommand: "brew install --cask getinkling/tap/inkling",
  },
  {
    key: "beta",
    label: "Beta",
    pathPrefix: "nightly",
    brewCommand: "brew install --cask getinkling/tap/inkling-nightly",
  },
];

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
    key: "deb",
    tab: "Debian",
    file: ".deb",
    fallbackSegment: "linux",
    target: "Debian & Ubuntu · amd64",
    art: "hills",
    pose: pose.wink,
  },
  {
    key: "appImage",
    tab: "AppImage",
    file: "AppImage",
    fallbackSegment: "linux",
    target: "Linux · x86_64",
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

  const channelIndex = channel === "beta" ? 1 : 0;
  const channelSpec = CHANNELS[channelIndex]!;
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
                  build.key === (selected?.key ?? "deb") && s.active,
                )}
                src={original(`art/${build.art}`)}
                alt=""
                // The page opens on the Linux art; the rest wait behind it and the page's text.
                fetchPriority={build.key === "deb" ? undefined : "low"}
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
                ? `${channel === "beta" ? `Beta v${activeRelease.version}` : `v${activeRelease.version}`}${day ? `, ${day}` : ""}`
                : channel === "beta"
                  ? "Beta builds"
                  : "Stable releases"}
            </a>
          </p>
          <div
            role="radiogroup"
            aria-label="Choose release channel"
            {...stylex.props(s.rise, s.channelChooser)}
          >
            <span
              aria-hidden="true"
              {...stylex.props(s.channelSlider, s.channelSlot(channelIndex))}
            />
            {CHANNELS.map((item) => (
              <label
                key={item.key}
                {...stylex.props(s.channelLabel, channel === item.key && s.checked)}
              >
                <input
                  type="radio"
                  name="release-channel"
                  checked={channel === item.key}
                  value={item.key}
                  onChange={() => {
                    setChannel(item.key);
                    setCopied(false);
                  }}
                  {...stylex.props(s.fill, s.input)}
                />
                {item.label}
              </label>
            ))}
          </div>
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
                        : `Download ${channelSpec.label} for ${selected.tab}`}
                    </span>
                  </span>
                </a>
                <p key={`${channel}-${selected.key}-meta`} {...stylex.props(s.change, s.target)}>
                  {selected.target}
                  {channel === "beta" ? " · Beta channel" : ""}
                </p>
              </>
            ) : (
              <p {...stylex.props(s.change, s.target)}>Choose a build for your computer.</p>
            )}
          </div>
          <div {...stylex.props(s.rise, s.brewCard)}>
            <div {...stylex.props(s.brewRow)}>
              <code {...stylex.props(s.brewCode)}>{channelSpec.brewCommand}</code>
              <button
                type="button"
                onClick={copyBrewCommand}
                aria-label="Copy Homebrew install command"
                {...stylex.props(s.brewCopy)}
              >
                <Icon icon={copied ? CheckIcon : CopyIcon} size={14} aria-hidden="true" />
                <span>{copied ? "Copied" : "Copy"}</span>
              </button>
            </div>
            <p {...stylex.props(s.brewNote)}>
              macOS Homebrew cask ·{" "}
              <a
                href={homebrewTapUrl}
                target="_blank"
                rel="noreferrer"
                {...stylex.props(s.metaLink)}
              >
                getinkling/homebrew-tap ↗
              </a>
            </p>
          </div>
          <div {...stylex.props(s.rise, s.more)}>
            <a href="/changelog" {...stylex.props(s.link)}>
              What’s new
            </a>
            <a href={releases} target="_blank" rel="noreferrer" {...stylex.props(s.link)}>
              All releases on GitHub ↗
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
    padding: "max(100px, 11svh) 16px max(86px, 11svh)",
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
    margin: 0,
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
    margin: "16px 0 clamp(16px, 2.8svh, 28px)",
    textShadow: `0 2px 12px ${d.metaShadow}`,
    textWrap: "balance",
  },
  metaLink: {
    color: "inherit",
    textUnderlineOffset: "4px",
    textDecorationColor: { default: c.peach, ":hover": "currentColor" },
  },
  channelChooser: {
    boxSizing: "border-box",
    width: "212px",
    display: "grid",
    gridTemplateColumns: "repeat(2,minmax(0,1fr))",
    borderRadius: "50px",
    padding: "4px",
    marginBottom: "14px",
    position: "relative",
    backgroundColor: d.chooser,
    border: `1px solid ${c.cream30}`,
    backdropFilter: "blur(14px)",
  },
  channelSlider: {
    position: "absolute",
    inset: "4px auto 4px 4px",
    width: "calc((100% - 8px)/2)",
    borderRadius: "99px",
    backgroundColor: c.cream,
    transition: {
      default: "transform .4s cubic-bezier(.77,0,.175,1)",
      [media.reduced]: "none",
    },
  },
  channelSlot: (index: number) => ({ transform: `translateX(${index * 100}%)` }),
  channelLabel: {
    position: "relative",
    display: "grid",
    placeItems: "center",
    minHeight: "34px",
    color: c.cream,
    fontWeight: 600,
    fontSize: "13px",
    cursor: "pointer",
    transition: { default: "color .18s .08s", [media.reduced]: "none" },
    borderRadius: "99px",
    outline: { default: null, ":has(:focus-visible)": `2px solid ${c.peach}` },
    outlineOffset: "2px",
  },
  chooser: {
    boxSizing: "border-box",
    width: "min(470px, 100%)",
    display: "grid",
    gridTemplateColumns: "repeat(4,minmax(0,1fr))",
    borderRadius: "50px",
    padding: "5px",
    position: "relative",
    backgroundColor: d.chooser,
    border: `1px solid ${c.cream30}`,
    backdropFilter: "blur(14px)",
  },
  // Delta Cafés’ sliding highlight, adapted to four equal slots.
  slider: {
    position: "absolute",
    inset: "5px auto 5px 5px",
    width: "calc((100% - 10px)/4)",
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
    fontSize: { default: "14px", [small]: "clamp(11px, 3.3vw, 14px)" },
    cursor: "pointer",
    transition: { default: "color .18s .12s", [media.reduced]: "none" },
    borderRadius: "99px",
    outline: { default: null, ":has(:focus-visible)": `2px solid ${c.peach}` },
    outlineOffset: "2px",
  },
  checked: { color: c.ink },
  input: { margin: 0, opacity: 0, cursor: "pointer" },
  info: {
    display: "grid",
    placeItems: "center",
    alignContent: "center",
    gap: { default: "14px", [short]: "10px" },
    margin: { default: "20px 0 18px", [short]: "14px 0 14px" },
    minHeight: "90px",
    width: "100%",
  },
  button: {
    width: "min(340px,100%)",
    gap: "10px",
    fontSize: { default: "16px", [small]: "clamp(13px, 3.85vw, 15px)" },
    height: "58px",
    padding: "0 14px",
    boxShadow: `0 14px 34px -10px ${d.buttonShadow}`,
  },
  target: {
    margin: 0,
    fontFamily: site.mono,
    fontSize: { default: "13px", [small]: "12px" },
    lineHeight: 1.5,
    textShadow: `0 1px 8px ${c.night}`,
  },
  brewCard: {
    boxSizing: "border-box",
    width: "min(510px, 100%)",
    display: "flex",
    flexDirection: "column",
    alignItems: "center",
    gap: "8px",
    marginBottom: "20px",
  },
  brewRow: {
    boxSizing: "border-box",
    width: "100%",
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: "10px",
    padding: "6px 6px 6px 14px",
    borderRadius: "999px",
    backgroundColor: d.chooser,
    border: `1px solid ${c.cream30}`,
    backdropFilter: "blur(14px)",
  },
  brewCode: {
    minWidth: 0,
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
    fontFamily: site.mono,
    fontSize: { default: "12.5px", [small]: "11.5px" },
    lineHeight: 1.4,
    color: c.cream,
    userSelect: "all",
  },
  brewCopy: {
    flex: "none",
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    height: "32px",
    padding: "0 12px",
    borderRadius: "999px",
    border: 0,
    backgroundColor: { default: c.cream, ":hover": c.paper },
    color: c.ink,
    fontFamily: site.body,
    fontSize: "12.5px",
    fontWeight: 600,
    cursor: "pointer",
    outline: { default: "none", ":focus-visible": `2px solid ${c.peach}` },
    outlineOffset: "2px",
  },
  brewNote: {
    margin: 0,
    fontSize: "12.5px",
    lineHeight: 1.4,
    color: c.cream,
    opacity: 0.88,
    textShadow: `0 1px 8px ${c.night}`,
  },
  change: {
    animationName: { default: change, [media.reduced]: "none" },
    animationDuration: ".42s",
    animationTimingFunction: site.ease,
    animationFillMode: "both",
  },
  clip: { display: "inline-flex", overflow: "hidden", lineHeight: 1.3 },
  roll: {
    textShadow: "0 -2em 0 currentColor",
    transform: { default: null, [stylex.when.ancestor(":hover")]: "translateY(2em)" },
    transition: { default: "transform .3s cubic-bezier(.165,.84,.44,1)", [media.reduced]: "none" },
  },
  arrow: {
    animationName: {
      default: "none",
      "@media (prefers-reduced-motion: no-preference)": {
        default: "none",
        [stylex.when.ancestor(":hover")]: drop,
      },
    },
    animationDuration: ".55s",
    animationTimingFunction: "cubic-bezier(.165,.84,.44,1)",
  },
  more: {
    display: "flex",
    gap: { default: "22px", [small]: "14px" },
    alignItems: "center",
    justifyContent: "center",
    flexWrap: "wrap",
  },
  link: {
    fontSize: { default: "14px", [small]: "13px" },
    fontWeight: 550,
    color: c.cream,
    textShadow: `0 1px 8px ${c.night}`,
    textDecorationLine: "underline",
    textUnderlineOffset: "5px",
    textDecorationColor: { default: d.underline, ":hover": "currentColor" },
  },
});
