import { useEffect, useLayoutEffect, useRef, useState } from "react";
import * as stylex from "@stylexjs/stylex";
import { paintColor as c, siteCardColor as card } from "@inkling/ui/tokens.stylex";
import { useReducedMotion } from "../../../renderer/src/mascot/motion.ts";
import type { MascotPose } from "../../../renderer/src/mascot/player.ts";
import { LiveBlot } from "../pages/LiveBlot.tsx";
import { site, media } from "./site.stylex.ts";
import { base } from "./shared.ts";
import { column, type } from "./type.ts";
import { reveal, useReveal } from "./scrollMotion.ts";
import { PRINTS, type Print } from "./keepsakes.ts";
import { Mark } from "./Mark.tsx";

type Item = {
  id: string;
  kind: "image" | "note" | "quote" | "pdf" | "shot";
  title: string;
  body?: string;
  src?: string;
  words: string;
};

const ITEMS: Item[] = [
  {
    id: "saturn",
    kind: "image",
    title: "Saturn at equinox",
    src: "/media/things/saturn-equinox.webp",
    words: "saturn rings planet space",
  },
  {
    id: "seneca",
    kind: "quote",
    title: "It is not that we have a short time to live, but that we waste a lot of it.",
    body: "Seneca",
    words: "quote about time life waste short stoic",
  },
  {
    id: "shower",
    kind: "image",
    title: "Sudden Shower over Shin-Ōhashi Bridge",
    src: "/media/things/sudden-shower.webp",
    words: "rain bridge storm japanese woodblock print hiroshige umbrella river",
  },
  {
    id: "rail",
    kind: "pdf",
    title: "Kansai rail pass: how to use",
    body: "PDF · 4 pages",
    words: "train rail pass ticket kyoto osaka japan trip pdf seats",
  },
  {
    id: "wheat",
    kind: "image",
    title: "Wheat Field with Cypresses",
    src: "/media/things/wheat-field.webp",
    words: "painting gogh yellow wheat field clouds trees summer",
  },
  {
    id: "earth",
    kind: "image",
    title: "Earthrise",
    src: "/media/things/earthrise.webp",
    words: "earth moon orbit planet apollo photo marble",
  },
  {
    id: "weekend",
    kind: "note",
    title: "A weekend by the water",
    body: "Bring a notebook, a camera and a warm layer.",
    words: "packing list weekend water lake camera notebook note",
  },
  {
    id: "wave",
    kind: "image",
    title: "The Great Wave off Kanagawa",
    src: "/media/things/great-wave.webp",
    words: "blue wave sea ocean water japanese woodblock print hokusai boats",
  },
  {
    id: "booking",
    kind: "shot",
    title: "Booking confirmed",
    body: "Kyoto · 3 nights",
    words: "hotel booking confirmation reservation screenshot check nights kyoto",
  },
  {
    id: "apollo",
    kind: "image",
    title: "Apollo 11 lifts off",
    src: "/media/things/apollo-11-launch.webp",
    words: "rocket launch apollo space fire nasa",
  },
  {
    id: "kiyo",
    kind: "image",
    title: "Kiyomizu-dera, around 1890",
    src: "/media/things/kiyomizu.webp",
    words: "kyoto temple japan old photo spring",
  },
  {
    id: "thoreau",
    kind: "quote",
    title: "I went to the woods because I wished to live deliberately.",
    body: "Thoreau",
    words: "quote woods nature live deliberately forest walden",
  },
  {
    id: "aurora",
    kind: "image",
    title: "Aurora from the space station",
    src: "/media/things/aurora-iss.webp",
    words: "aurora green lights night sky station",
  },
  {
    id: "coffee",
    kind: "note",
    title: "A slow morning",
    body: "Coffee, toast, a book. No hurry.",
    words: "coffee toast breakfast morning note slow book",
  },
  {
    id: "arashi",
    kind: "image",
    title: "Arashiyama in full bloom",
    src: "/media/things/arashiyama.webp",
    words: "kyoto spring cherry blossom sakura river japan woodblock",
  },
];

const QUERIES = [
  "a big blue wave",
  "rain on a bridge",
  "that hotel confirmation",
  "something about time",
  "kyoto in spring",
  "the moon from orbit",
];
const SKIP = new Set([
  "a",
  "an",
  "the",
  "of",
  "on",
  "in",
  "from",
  "that",
  "this",
  "my",
  "something",
  "about",
  "big",
  "with",
  "and",
  "for",
  "to",
  "i",
  "one",
]);

function search(query: string): string[] {
  const words = query
    .toLowerCase()
    .split(/[^\p{L}]+/u)
    .filter((w) => w.length > 1 && !SKIP.has(w));
  if (!words.length) return [];
  const scored = ITEMS.map((item) => {
    const have = `${item.words} ${item.title}`.toLowerCase().split(/[^\p{L}]+/u);
    return { id: item.id, score: words.filter((w) => have.some((h) => h.startsWith(w))).length };
  });
  const best = Math.max(...scored.map((s) => s.score));
  if (!best) return [];
  return scored
    .filter((s) => s.score >= Math.ceil(best * 0.6))
    .sort((a, b) => b.score - a.score)
    .slice(0, 3)
    .map((s) => s.id);
}

// Moves the matching cards from wherever they are into the middle of the wall.
function gather(wall: HTMLElement, ids: string[]) {
  const cards = [...wall.querySelectorAll<HTMLElement>("[data-id]")];
  const found = ids.map((id) => cards.find((c) => c.dataset.id === id)!).filter(Boolean);
  const gap = 22;
  const tall = Math.min(wall.clientHeight * 0.8, 340, Math.max(170, innerHeight - 438));
  const room = (wall.clientWidth - gap * (found.length + 1)) / Math.max(1, found.length);
  const scales = found.map((c) =>
    Math.min(tall / c.offsetHeight, Math.min(room, 440) / c.offsetWidth),
  );
  const total =
    found.reduce((sum, c, i) => sum + c.offsetWidth * scales[i], 0) + gap * (found.length - 1);
  let x = (wall.clientWidth - total) / 2;
  cards.forEach((card) => {
    if (!found.includes(card)) card.style.transform = "";
  });
  found.forEach((card, i) => {
    const width = card.offsetWidth * scales[i];
    const dx = x + width / 2 - (card.offsetLeft + card.offsetWidth / 2);
    const middle =
      wall.clientWidth < 620 ? (card.offsetHeight * scales[i]) / 2 : wall.clientHeight / 2;
    const dy = middle - (card.offsetTop + card.offsetHeight / 2);
    card.style.transform = `translate(${dx}px, ${dy}px) scale(${scales[i]})`;
    x += width + gap;
  });
}

// Attentive comes up most, so the other faces read as passing moods.
const faces: MascotPose["expression"][] = [
  "attentif",
  "attentif",
  "confus",
  "timide",
  "blase",
  "somnolent",
];

function SearchBlot({ found }: { found: boolean }) {
  const reduced = useReducedMotion();
  const [face, setFace] = useState<MascotPose["expression"]>("attentif");
  useEffect(() => {
    if (found || reduced) return;
    const timer = window.setTimeout(
      () => {
        const next = faces.filter((other) => other !== face);
        setFace(next[Math.floor(Math.random() * next.length)] ?? "attentif");
      },
      2000 + Math.random() * 2000,
    );
    return () => window.clearTimeout(timer);
  }, [face, found, reduced]);
  const expression = found ? "surpris" : reduced ? "attentif" : face;
  return (
    <LiveBlot pose={{ state: "inkling-drift", expression }} size={74} tone="ink" style={s.blot} />
  );
}

export function Find({
  lead,
  request,
  remember,
}: {
  lead: string;
  request: { print: Print } | null;
  remember: (item: Print) => void;
}) {
  const [typed, setQuery] = useState("");
  const [selection, choose] = useState<{ request: typeof request; text: string } | null>(null);
  const [hover, setHover] = useState("");
  const [heading, shown] = useReveal<HTMLDivElement>();
  const auto = !selection && !request;
  const query = selection?.request === request ? selection.text : (request?.print.query ?? typed);
  const [seen, setSeen] = useState(false);
  const section = useRef<HTMLElement>(null);
  const wall = useRef<HTMLDivElement>(null);
  const hits = search(query);
  const key = hits.join();

  useLayoutEffect(() => {
    const element = wall.current;
    if (!element) return;
    const place = () => gather(element, key ? key.split(",") : []);
    place();
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, [key, wall]);

  useEffect(() => {
    const watch = new IntersectionObserver(([e]) => setSeen(e.isIntersecting), { threshold: 0.3 });
    if (section.current) watch.observe(section.current);
    return () => watch.disconnect();
  }, []);

  // Types the example searches by itself until the visitor takes over.
  useEffect(() => {
    if (!auto || !seen || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    let timer = 0;
    let n = 0;
    let length = 0;
    const examples = [lead, ...QUERIES.filter((q) => q !== lead)];
    const type = () => {
      const text = examples[n % examples.length];
      length += 1;
      setQuery(text.slice(0, length));
      if (length < text.length) timer = window.setTimeout(type, 62);
      else
        timer = window.setTimeout(() => {
          setQuery("");
          n += 1;
          length = 0;
          timer = window.setTimeout(type, 700);
        }, 2400);
    };
    timer = window.setTimeout(type, 500);
    return () => {
      clearTimeout(timer);
    };
  }, [auto, seen, lead]);

  useEffect(() => {
    if (!request) return;

    const field = section.current?.querySelector("input");
    if (matchMedia("(pointer: fine)").matches) field?.focus({ preventScroll: true });
    else
      section.current
        ?.querySelector<HTMLElement>(`[data-id="${request.print.id}"]`)
        ?.focus({ preventScroll: true });
  }, [request]);

  const take = (text: string) => {
    choose({ request, text });
    const [first] = search(text);
    const print = PRINTS.find((p) => p.id === first);
    if (print) remember(print);
  };

  return (
    <section {...stylex.props(s.find)} id="find" ref={section}>
      <div
        ref={heading}
        {...stylex.props(column.wrap, s.head, reveal.hidden, shown && reveal.shown)}
      >
        <h2 {...stylex.props(type.display)}>
          Describe it. <em {...stylex.props(type.accent)}>It comes back.</em>
        </h2>
        <p {...stylex.props(type.body, s.lede)}>
          inkling searches the words you type and what they mean, including text inside pictures and
          scanned PDFs.
        </p>
      </div>
      <div {...stylex.props(column.wrap)}>
        <div data-find-bar="" {...stylex.props(s.bar)}>
          <SearchBlot found={hits.length > 0} />
          <svg
            {...stylex.props(s.icon)}
            width="20"
            height="20"
            viewBox="0 0 20 20"
            aria-hidden="true"
          >
            <circle cx="8.5" cy="8.5" r="6" fill="none" stroke="currentColor" strokeWidth="2" />
            <path d="m13 13 5 5" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
          </svg>
          <input
            {...stylex.props(s.input)}
            value={query}
            placeholder="Describe what you remember"
            aria-label="Search the sample library"
            onFocus={() => {
              if (auto && !request) take("");
            }}
            onChange={(e) => take(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") take("");
            }}
          />
          {query && !auto && (
            <button
              {...stylex.props(base.button, base.focus, s.clear)}
              type="button"
              aria-label="Clear search"
              onClick={() => take("")}
            >
              <Mark kind="close" size={12} />
            </button>
          )}
          <span {...stylex.props(s.count)} role="status" aria-live={auto ? "off" : "polite"}>
            {query ? `${hits.length} found` : `${ITEMS.length} saved`}
          </span>
        </div>
        <div {...stylex.props(s.chips)}>
          {QUERIES.map((q) => (
            <button
              key={q}
              type="button"
              aria-pressed={query === q}
              {...stylex.props(base.button, base.focus, s.chip, query === q && s.on)}
              onClick={() => take(query === q ? "" : q)}
            >
              {q}
            </button>
          ))}
        </div>
        <div {...stylex.props(s.wall)} ref={wall}>
          {ITEMS.map((item) => (
            <button
              key={item.id}
              type="button"
              data-id={item.id}
              data-hit={hits.includes(item.id)}
              onPointerEnter={() => setHover(item.id)}
              onPointerLeave={() => setHover("")}
              {...stylex.props(
                base.button,
                base.focus,
                s.card,
                !item.src && s.text,
                item.kind === "quote" && s.quote,
                item.kind === "shot" && s.shot,
                item.kind === "pdf" && s.pdf,
                hits.includes(item.id) && s.hit,
                !hits.includes(item.id) && hits.length > 0 && s.blur,
              )}
              onClick={() =>
                take(
                  hits.includes(item.id) && !auto
                    ? ""
                    : (PRINTS.find((p) => p.id === item.id)?.query ??
                        item.words.split(" ").slice(0, 2).join(" ")),
                )
              }
              aria-label={item.title}
            >
              {item.src ? (
                <img {...stylex.props(s.image)} src={item.src} alt="" loading="lazy" />
              ) : (
                <>
                  <b {...stylex.props(s.bold, item.kind === "quote" && s.italic)}>
                    {item.kind === "shot" && <span {...stylex.props(s.check)}>✓ </span>}
                    {item.title}
                  </b>
                  <span
                    {...stylex.props(
                      s.body,
                      item.kind === "shot" && s.faint,
                      (item.kind === "quote" || item.kind === "pdf") && s.hide,
                    )}
                  >
                    {item.body}
                  </span>
                </>
              )}
              {item.src && (
                <span
                  {...stylex.props(
                    s.title,
                    (hits.includes(item.id) || hover === item.id) && s.active,
                  )}
                >
                  {item.title}
                </span>
              )}
            </button>
          ))}
        </div>
      </div>
    </section>
  );
}

const s = stylex.create({
  find: {
    position: "relative",
    padding: "clamp(90px,12vh,150px) 0 clamp(80px,10vh,130px)",
    scrollMarginTop: 20,
  },
  head: { display: "grid", justifyItems: "center", gap: 18, textAlign: "center" },
  lede: { maxWidth: 520, fontSize: 18, color: c.ink64 },
  bar: {
    boxSizing: "border-box",
    position: "relative",
    display: "flex",
    alignItems: "center",
    gap: 14,
    width: "min(660px,100%)",
    height: { default: 70, [media.compact]: 58 },
    margin: "64px auto 0",
    paddingInline: { default: 24, [media.compact]: 18 },
    borderRadius: 999,
    backgroundColor: c.cream,
    boxShadow: {
      default: `0 24px 50px -26px ${c.umber50},0 0 0 1px ${c.ink12}`,
      ":focus-within": `0 30px 60px -26px ${c.cobalt50},0 0 0 2px ${c.cobalt}`,
    },
    transitionProperty: "box-shadow",
    transitionDuration: ".3s",
  },
  icon: { flex: "none", color: c.ink64 },
  input: {
    flex: 1,
    minWidth: 0,
    borderStyle: "none",
    outline: "none",
    backgroundColor: "transparent",
    fontWeight: 500,
    fontSize: { default: 20, [media.compact]: 16 },
    fontFamily: site.sans,
    color: c.ink,
  },
  clear: {
    flex: "none",
    backgroundColor: { default: c.paperDeep, ":hover": c.peach },
    display: "grid",
    placeItems: "center",
    width: 32,
    height: 32,
    borderRadius: "50%",
  },
  blot: { position: "absolute", right: 56, bottom: "calc(100% - 4px)" },
  count: {
    flex: "none",
    fontFamily: site.mono,
    fontSize: 12,
    color: c.ink64,
    display: { default: "block", [media.compact]: "none" },
  },
  chips: { display: "flex", flexWrap: "wrap", justifyContent: "center", gap: 8, marginTop: 20 },
  chip: {
    height: 36,
    paddingInline: 15,
    border: `1px solid ${c.ink12}`,
    borderRadius: 99,
    fontSize: 13,
    fontWeight: 500,
    backgroundColor: { default: "transparent", ":hover": c.cream },
    transform: { default: null, ":hover": "translateY(-2px)" },
    transitionProperty: "background-color,color,transform",
    transitionDuration: ".24s",
  },
  on: { backgroundColor: c.ink, borderColor: c.ink, color: c.cream },
  wall: {
    position: "relative",
    display: "grid",
    gridTemplateColumns: {
      default: "repeat(5,minmax(0,1fr))",
      [media.compact]: "repeat(3,minmax(0,1fr))",
    },
    gridAutoRows: { default: "150px", [media.compact]: "112px" },
    gap: { default: 16, [media.compact]: 10 },
    marginTop: { default: 52, [media.compact]: 36 },
  },
  card: {
    position: "relative",
    display: "flex",
    flexDirection: "column",
    gap: 8,
    borderRadius: 14,
    overflow: "hidden",
    backgroundColor: c.cream,
    textAlign: "left",
    boxShadow: `0 14px 30px -22px ${c.umber70},0 0 0 1px ${c.ink12}`,
    transitionProperty: "transform,opacity,filter,box-shadow",
    transitionDuration: { default: ".85s,.5s,.5s,.5s", [media.reduced]: "0s" },
    transitionTimingFunction: "cubic-bezier(.2,.9,.2,1.08),ease,ease,ease",
  },
  image: { display: "block", width: "100%", height: "100%", objectFit: "cover" },
  text: { padding: { default: 16, [media.compact]: 10 }, justifyContent: "space-between" },
  bold: {
    fontSize: { default: 14, [media.compact]: 11.5 },
    lineHeight: 1.25,
    letterSpacing: "-.01em",
  },
  body: {
    fontSize: { default: 12.5, [media.compact]: 10 },
    fontWeight: 500,
    color: c.ink76,
    lineHeight: 1.35,
  },
  hide: { display: { default: "block", [media.compact]: "none" } },
  quote: { backgroundColor: card.quote },
  italic: { fontFamily: site.serif, fontStyle: "italic", fontWeight: 500, lineHeight: 1.35 },
  pdf: { backgroundColor: card.pdf },
  shot: { backgroundColor: card.screenshot, color: c.cream },
  check: { color: card.check },
  faint: { color: c.cream72 },
  title: {
    position: "absolute",
    left: 6,
    right: 6,
    bottom: 6,
    padding: "4px 8px",
    borderRadius: 7,
    backgroundColor: c.cream94,
    fontSize: 10.5,
    fontWeight: 600,
    whiteSpace: "nowrap",
    overflow: "hidden",
    textOverflow: "ellipsis",
    opacity: 0,
    transform: "translateY(6px)",
    transitionProperty: "opacity,transform",
    transitionDuration: ".3s",
  },
  active: { opacity: 1, transform: "none" },
  blur: { opacity: 0.16, filter: "blur(3px) saturate(.4)" },
  hit: { zIndex: 5, boxShadow: `0 30px 50px -20px ${c.indigo55},0 0 0 1px ${c.cobalt50}` },
});
