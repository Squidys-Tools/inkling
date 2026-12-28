import { useEffect, useLayoutEffect, useRef, useState } from "react";
import * as stylex from "@stylexjs/stylex";
import { CheckIcon, Icon, SearchIcon } from "inkling-ui/icons";
import { paintColor as c, siteCardColor as card } from "../tokens.stylex.ts";
import { useReducedMotion } from "../../../renderer/src/mascot/motion.ts";
import type { MascotPose } from "../../../renderer/src/mascot/player.ts";
import { LiveBlot } from "../pages/LiveBlot.tsx";
import { site, media } from "./site.stylex.ts";
import { base } from "./shared.ts";
import { column, type } from "./type.ts";
import { reveal, useReveal } from "./scrollMotion.ts";
import { PRINTS, type Print } from "./keepsakes.ts";
import { Mark } from "./Mark.tsx";
import { cover, picture } from "../media.ts";
import { s } from "./findStyles.ts";

type Item = {
  id: string;
  kind: "image" | "note" | "quote" | "pdf" | "shot";
  title: string;
  body?: string;
  /** A picture under src/media, without `.webp`. */
  src?: string;
  words: string;
};

const ITEMS: Item[] = [
  {
    id: "saturn",
    kind: "image",
    title: "Saturn at equinox",
    src: "things/saturn-equinox",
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
    src: "things/sudden-shower",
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
    src: "things/wheat-field",
    words: "painting gogh yellow wheat field clouds trees summer",
  },
  {
    id: "earth",
    kind: "image",
    title: "Earthrise",
    src: "things/earthrise",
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
    src: "things/great-wave",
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
    src: "things/apollo-11-launch",
    words: "rocket launch apollo space fire nasa",
  },
  {
    id: "kiyo",
    kind: "image",
    title: "Kiyomizu-dera, around 1890",
    src: "things/kiyomizu",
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
    src: "things/aurora-iss",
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
    src: "things/arashiyama",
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
          <Icon
            icon={SearchIcon}
            size={20}
            strokeWidth={2.4}
            aria-hidden="true"
            {...stylex.props(s.icon)}
          />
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
                <img
                  {...stylex.props(s.image)}
                  {...picture(item.src, cover(item.src, 230, 150))}
                  alt=""
                  loading="lazy"
                />
              ) : (
                <>
                  <b {...stylex.props(s.bold, item.kind === "quote" && s.italic)}>
                    {item.kind === "shot" && (
                      <Icon icon={CheckIcon} size={12} strokeWidth={2.8} aria-hidden="true" {...stylex.props(s.check)} />
                    )}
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
