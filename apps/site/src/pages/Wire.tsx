import * as stylex from "@stylexjs/stylex";
import { paintColor, pageColor } from "../tokens.stylex.ts";
import { useEffect, useRef, useState } from "react";
import { useReducedMotion } from "../../../renderer/src/mascot/motion.ts";
import { LiveBlot } from "./LiveBlot.tsx";
import { media, site } from "../landing/site.stylex.ts";
import { column, type } from "../landing/type.ts";
import { cover, picture } from "../media.ts";

const acts = [
  {
    id: "save",
    label: "Save a web page",
    out: "the page’s address",
    back: "the page, to keep",
    verdict: "It fetches that page.",
    text: "inkling goes to the address you saved and brings the page home.",
  },
  {
    id: "play",
    label: "Play a video or X post",
    out: "a request for it",
    back: "the video or post",
    verdict: "Only what you open.",
    text: "Videos and X posts load from where they live, when you open them.",
  },
  {
    id: "update",
    label: "Check for an update",
    out: "the app version",
    back: "is there a newer one",
    verdict: "Never your library.",
    text: "On Windows and Linux it asks GitHub at launch, or when you ask.",
  },
  {
    id: "search",
    label: "Search your library",
    out: null,
    back: null,
    verdict: "Nothing leaves.",
    text: "Search runs on your own computer, and so does reading the words in pictures and scans. Pull the cable, it still works.",
  },
];
const photos = ["great-wave", "arashiyama", "wheat-field", "kiyomizu", "sudden-shower"];

export function Wire() {
  const [pick, setPick] = useState(0);
  const [auto, setAuto] = useState(true);
  const [seen, setSeen] = useState(false);
  const ref = useRef<HTMLElement>(null);
  const reduced = useReducedMotion();
  const act = acts[pick];
  const online = Boolean(act.out);
  const soaking = auto && !reduced;
  useEffect(() => {
    const section = ref.current;
    if (!section) return;
    // A band across the middle of the viewport, not a share of the section: the section can be
    // taller than a short window, and its height shifts as the verdict changes.
    const watch = new IntersectionObserver(([entry]) => setSeen(Boolean(entry?.isIntersecting)), {
      rootMargin: "-35% 0px -35% 0px",
    });
    watch.observe(section);
    return () => watch.disconnect();
  }, []);
  return (
    <section ref={ref} {...stylex.props(s.section)}>
      <div {...stylex.props(column.wrap)}>
        <h2 data-reveal-03="" data-scroll="" {...stylex.props(type.display, s.heading)}>
          So when does it <em {...stylex.props(type.accent)}>go online?</em>
        </h2>
        <div role="group" aria-label="Pick something you do" {...stylex.props(s.tabs)}>
          {acts.map((choice, i) => (
            <button
              type="button"
              key={choice.id}
              aria-pressed={pick === i}
              onClick={() => {
                setAuto(false);
                setPick(i);
              }}
              {...stylex.props(s.tab, pick === i && (soaking ? s.soaking : s.selected))}
            >
              {choice.label}
              {soaking && pick === i && (
                <span
                  aria-hidden="true"
                  onAnimationEnd={() => setPick((pick + 1) % acts.length)}
                  {...stylex.props(s.soak, !seen && s.paused)}
                >
                  {choice.label}
                </span>
              )}
            </button>
          ))}
        </div>
        <div {...stylex.props(s.stage)}>
          <div {...stylex.props(s.home)}>
            <span {...stylex.props(s.label)}>Your computer</span>
            <div key={act.id} {...stylex.props(s.things)}>
              {photos.map((name, i) => (
                <img
                  key={name}
                  {...picture(`things/${name}`, cover(`things/${name}`, 120, 90))}
                  loading="lazy"
                  alt=""
                  {...stylex.props(s.photo, s.delay(i * 0.04))}
                />
              ))}
              <span
                aria-hidden="true"
                {...stylex.props(s.slot, seen && act.id === "save" && s.landing)}
              >
                +
              </span>
            </div>
            <div {...stylex.props(s.files)}>
              <span {...stylex.props(s.file)}>library.sqlite</span>
              <span {...stylex.props(s.file)}>files/</span>
            </div>
            <LiveBlot
              pose={{ state: "inkling-drift", expression: online ? "surpris" : "somnolent" }}
              size={76}
              follow
              style={s.blot}
            />
          </div>
          <div aria-hidden="true" key={act.id} {...stylex.props(s.line)}>
            <i {...stylex.props(s.cable, online && s.cableOn, !seen && s.paused)} />
            {online ? (
              <>
                <span {...stylex.props(s.packet, !seen && s.paused)}>{act.out}</span>
                <span {...stylex.props(s.packet, s.packetBack, !seen && s.paused)}>{act.back}</span>
              </>
            ) : (
              <b {...stylex.props(s.cut)}>0 bytes sent</b>
            )}
          </div>
          <div {...stylex.props(s.net, !online && s.offline)}>
            <svg viewBox="0 0 120 120" aria-hidden="true" {...stylex.props(s.globe)}>
              <circle cx="60" cy="60" r="46" />
              <ellipse cx="60" cy="60" rx="20" ry="46" />
              <ellipse cx="60" cy="60" rx="38" ry="46" />
              <path d="M14 60h92M21 37h78M21 83h78" />
            </svg>
            <span {...stylex.props(s.label)}>The internet</span>
          </div>
        </div>
        <p aria-live={auto ? "off" : "polite"} {...stylex.props(s.verdict)}>
          <b {...stylex.props(s.verdictLead)}>{act.verdict}</b> {act.text}
        </p>
      </div>
    </section>
  );
}

// The ink's leading edge is lumpy, like the blot's; it squares off as it reaches the end.
const soak = stylex.keyframes({
  from: { clipPath: "inset(0 100% 0 0 round 0 22px 28px 0 / 0 18px 26px 0)" },
  "88%": { clipPath: "inset(0 6% 0 0 round 0 22px 28px 0 / 0 18px 26px 0)" },
  to: { clipPath: "inset(0 0 0 0 round 0 0 0 0 / 0 0 0 0)" },
});
const arrive = stylex.keyframes({
  from: { opacity: 0.2, transform: "scale(.94)" },
  to: { opacity: 1, transform: "none" },
});
const land = stylex.keyframes({
  "0%,78%": { backgroundColor: "transparent", transform: "scale(1)" },
  "80%": { backgroundColor: paintColor.peach, transform: "scale(1.18)" },
  "90%,100%": { backgroundColor: paintColor.peach, transform: "scale(1)" },
});
const flow = stylex.keyframes({ to: { backgroundPosition: "16px 0" } });
const flowDown = stylex.keyframes({ to: { backgroundPosition: "0 16px" } });
const outbound = stylex.keyframes({
  "0%": { left: 0, transform: "translateX(0)", opacity: 0 },
  "6%": { opacity: 1 },
  "38%": { left: "100%", transform: "translateX(-100%)", opacity: 1 },
  "48%,100%": { left: "100%", transform: "translateX(-100%)", opacity: 0 },
});
const inbound = stylex.keyframes({
  "0%,42%": { left: "100%", transform: "translateX(-100%)", opacity: 0 },
  "50%": { opacity: 1 },
  "80%": { left: 0, transform: "translateX(0)", opacity: 1 },
  "90%,100%": { left: 0, transform: "translateX(0)", opacity: 0 },
});
const down = stylex.keyframes({
  "0%": { top: 0, opacity: 0 },
  "6%": { opacity: 1 },
  "38%": { top: "calc(100% - 34px)", opacity: 1 },
  "48%,100%": { top: "calc(100% - 34px)", opacity: 0 },
});
const up = stylex.keyframes({
  "0%,42%": { top: "calc(100% - 34px)", opacity: 0 },
  "50%": { opacity: 1 },
  "80%": { top: 0, opacity: 1 },
  "90%,100%": { top: 0, opacity: 0 },
});
const s = stylex.create({
  section: {
    padding: "clamp(84px,11vh,120px) 0 clamp(70px,10vh,120px)",
    backgroundColor: paintColor.paper,
    textAlign: "center",
  },
  heading: { fontSize: "clamp(38px,4.8vw,70px)" },
  tabs: {
    display: "flex",
    flexWrap: "wrap",
    justifyContent: "center",
    gap: "10px",
    marginTop: "28px",
  },
  tab: {
    position: "relative",
    overflow: "hidden",
    height: "46px",
    padding: "0 20px",
    borderWidth: "1px",
    borderStyle: "solid",
    borderColor: paintColor.ink12,
    borderRadius: "99px",
    backgroundColor: paintColor.cream,
    color: paintColor.ink,
    fontFamily: site.sans,
    fontSize: "14px",
    fontWeight: 600,
    cursor: "pointer",
    transform: { default: null, ":hover": "translateY(-2px)" },
    transition: {
      default: `background-color .25s, color .25s, transform .35s ${site.ease}`,
      [media.reduced]: "none",
    },
  },
  selected: {
    backgroundColor: paintColor.ink,
    borderColor: paintColor.ink,
    color: paintColor.cream,
  },
  soaking: { borderColor: paintColor.ink },
  soak: {
    position: "absolute",
    inset: 0,
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
    whiteSpace: "nowrap",
    backgroundColor: paintColor.ink,
    color: paintColor.cream,
    animationName: soak,
    animationDuration: "4.4s",
    animationTimingFunction: "linear",
    animationFillMode: "both",
  },
  stage: {
    display: "grid",
    gridTemplateColumns: {
      default: "minmax(0,5fr) minmax(0,5fr) minmax(0,3fr)",
      [media.compact]: "minmax(0,1fr)",
    },
    alignItems: "center",
    maxWidth: "1080px",
    margin: { default: "32px auto 0", [media.compact]: "70px auto 0" },
    textAlign: "left",
  },
  label: {
    fontFamily: site.mono,
    fontSize: "13px",
    letterSpacing: ".14em",
    textTransform: "uppercase",
  },
  home: {
    position: "relative",
    padding: "22px",
    borderRadius: "26px",
    backgroundColor: paintColor.night,
    color: paintColor.cream,
    boxShadow: `0 40px 80px -40px ${paintColor.shadow75}`,
  },
  things: {
    display: "grid",
    gridTemplateColumns: "repeat(3,minmax(0,1fr))",
    gap: "10px",
    marginTop: "18px",
  },
  photo: {
    display: "block",
    width: "100%",
    aspectRatio: "4 / 3",
    objectFit: "cover",
    borderRadius: "10px",
    animation: { default: `${arrive} .6s ${site.ease} both`, [media.reduced]: "none" },
  },
  delay: (seconds: number) => ({ animationDelay: `${seconds}s` }),
  slot: {
    display: "grid",
    placeItems: "center",
    width: "100%",
    aspectRatio: "4 / 3",
    borderRadius: "10px",
    boxShadow: `inset 0 0 0 1.5px ${paintColor.cream20}`,
    fontFamily: site.mono,
    fontSize: "28px",
    color: pageColor.cream45,
  },
  landing: {
    animation: { default: `${land} 4.4s ${site.ease} infinite`, [media.reduced]: "none" },
  },
  files: {
    display: "flex",
    flexWrap: "wrap",
    alignItems: "center",
    gap: "8px",
    minHeight: "58px",
    marginTop: "10px",
    paddingRight: "80px",
  },
  file: {
    padding: "7px 12px",
    borderRadius: "9px",
    backgroundColor: paintColor.cream09,
    fontFamily: site.mono,
    fontSize: "13px",
  },
  blot: { position: "absolute", right: "16px", bottom: "12px" },
  line: {
    position: "relative",
    alignSelf: "stretch",
    minHeight: { default: "180px", [media.compact]: "170px" },
  },
  cable: {
    position: "absolute",
    left: { default: 0, [media.compact]: "50%" },
    right: { default: 0, [media.compact]: "auto" },
    top: { default: "50%", [media.compact]: 0 },
    bottom: { default: "auto", [media.compact]: 0 },
    width: { default: "auto", [media.compact]: "3px" },
    height: { default: "3px", [media.compact]: "auto" },
    margin: { default: "-1.5px 0 0", [media.compact]: "0 0 0 -1.5px" },
    backgroundImage: {
      default: `repeating-linear-gradient(90deg,${paintColor.ink22} 0 8px,transparent 8px 16px)`,
      [media.compact]: `repeating-linear-gradient(${paintColor.ink22} 0 8px,transparent 8px 16px)`,
    },
  },
  cableOn: {
    backgroundImage: {
      default: `repeating-linear-gradient(90deg,${paintColor.cobalt} 0 8px,transparent 8px 16px)`,
      [media.compact]: `repeating-linear-gradient(${paintColor.cobalt} 0 8px,transparent 8px 16px)`,
    },
    animationName: { default: flow, [media.compact]: flowDown, [media.reduced]: "none" },
    animationDuration: ".7s",
    animationTimingFunction: "linear",
    animationIterationCount: "infinite",
  },
  packet: {
    position: "absolute",
    left: { default: 0, [media.compact]: "4px", [media.reduced]: "50%" },
    top: { default: "calc(50% - 46px)", [media.compact]: 0 },
    padding: "8px 14px",
    borderRadius: "99px",
    backgroundColor: paintColor.cobalt,
    color: paintColor.cream,
    fontFamily: site.mono,
    fontSize: "13.5px",
    whiteSpace: "nowrap",
    animationName: { default: outbound, [media.compact]: down, [media.reduced]: "none" },
    animationDuration: "4.4s",
    animationTimingFunction: "cubic-bezier(.6,0,.3,1)",
    animationIterationCount: "infinite",
    transform: { default: "none", [media.reduced]: "translateX(-50%)" },
  },
  packetBack: {
    top: { default: "calc(50% + 14px)", [media.compact]: "calc(100% - 34px)" },
    left: { default: 0, [media.compact]: "auto", [media.reduced]: "50%" },
    right: { default: "auto", [media.compact]: "4px", [media.reduced]: "auto" },
    backgroundColor: paintColor.peach,
    color: paintColor.ink,
    animationName: { default: inbound, [media.compact]: up, [media.reduced]: "none" },
  },
  paused: { animationPlayState: "paused" },
  cut: {
    position: "absolute",
    left: "50%",
    top: "50%",
    translate: "-50% -50%",
    padding: "9px 16px",
    borderRadius: "99px",
    backgroundColor: paintColor.paper,
    boxShadow: `inset 0 0 0 1.5px ${paintColor.ink}`,
    fontFamily: site.mono,
    fontSize: "12.5px",
    fontWeight: 400,
    whiteSpace: "nowrap",
  },
  net: {
    display: "grid",
    justifyItems: "center",
    gap: "14px",
    transition: { default: "opacity .4s", [media.reduced]: "none" },
  },
  globe: { width: "min(230px,100%)", fill: "none", stroke: paintColor.cobalt, strokeWidth: 1.6 },
  offline: { opacity: 0.48 },
  verdict: {
    maxWidth: "780px",
    margin: "30px auto 0",
    fontSize: { default: "19px", [media.compact]: "17px" },
    lineHeight: 1.55,
    color: paintColor.ink64,
  },
  verdictLead: { color: paintColor.ink },
});
