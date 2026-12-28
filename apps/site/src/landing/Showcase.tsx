import * as stylex from "@stylexjs/stylex";
import { useState } from "react";
import { Inspection } from "./Inspection.tsx";
import { galleryColor, paintColor } from "../tokens.stylex.ts";
import { reveal, useReveal, useScrollProgress } from "./scrollMotion.ts";
import { site, media } from "./site.stylex.ts";
import { column, type } from "./type.ts";
import { shot, Window } from "./Window.tsx";
import { Mark } from "./Mark.tsx";
import { original, picture } from "../media.ts";

export type PlateData = {
  id: string;
  art: string;
  shot: string;
  w: number;
  h: number;
  title: string;
  text: string;
  alt: string;
  wide?: boolean;
  crop?: boolean;
};

const PLATES: PlateData[] = [
  {
    id: "reader",
    art: "nocturne",
    shot: "reader",
    wide: true,
    w: 2176,
    h: 1360,
    title: "Articles open clean.",
    text: "A saved page reads like a page again, with nothing around it.",
    alt: "An article open in the inkling reader",
  },
  {
    id: "pdf",
    crop: true,
    art: "canyon",
    shot: "pdf",
    w: 2080,
    h: 1400,
    title: "PDFs count too.",
    text: "Scans are read as well, so the words inside turn up in search.",
    alt: "A saved PDF open in inkling",
  },
  {
    id: "pictures",
    crop: true,
    art: "coast",
    shot: "detail",
    w: 2080,
    h: 1400,
    title: "Pictures, up close.",
    text: "Open one and keep going: inkling can find images that look like it.",
    alt: "A saved picture open beside its details",
  },
  {
    id: "quotes",
    crop: true,
    art: "cedars",
    shot: "quote",
    w: 2080,
    h: 1400,
    title: "Quotes keep their source.",
    text: "The line you loved, and where you found it.",
    alt: "A saved quote open in inkling",
  },
  {
    id: "saving",
    art: "clouds",
    shot: "add",
    w: 2080,
    h: 1400,
    title: "Saving takes a second.",
    text: "Paste a link, drop a file or take a screenshot. The card shows up at once.",
    alt: "Adding something new to a Space",
  },
];

// How wide each screenshot is drawn, at most, from the plate's own layout below: on a phone a
// shot runs off the plate's right edge, and a wide plate's shot is most of the column.
const shotSizes =
  "(max-width: 600px) calc(100vw + 190px), (max-width: 900px) calc(100vw + 100px), 720px";
const wideShotSizes =
  "(max-width: 600px) calc(175vw - 70px), (max-width: 900px) calc(100vw + 100px), 1040px";

function Plate({ plate, open }: { plate: PlateData; open: () => void }) {
  const ref = useScrollProgress<HTMLElement>(1);
  return (
    <article
      ref={ref}
      id={plate.id}
      {...stylex.props(stylex.defaultMarker(), styles.plate, plate.wide && styles.plateWide)}
    >
      <img src={original(`art/${plate.art}`)} alt="" loading="lazy" {...stylex.props(styles.art)} />
      <div {...stylex.props(styles.copy, plate.wide && styles.copyWide)}>
        <h3 {...stylex.props(type.title)}>{plate.title}</h3>
        <p {...stylex.props(type.body, styles.text)}>{plate.text}</p>
      </div>
      <div
        {...stylex.props(
          styles.shot,
          plate.crop && styles.shotCropped,
          plate.wide && styles.shotWide,
        )}
      >
        <div {...stylex.props(styles.lift)}>
          <Window bar={false}>
            <img
              {...picture(`app/${plate.shot}`, plate.wide ? wideShotSizes : shotSizes)}
              width={plate.w}
              height={plate.h}
              alt={plate.alt}
              loading="lazy"
              {...stylex.props(shot.image, plate.crop && styles.cropped)}
            />
          </Window>
        </div>
      </div>
      <button
        type="button"
        aria-haspopup="dialog"
        aria-label={`Enlarge: ${plate.title}`}
        onClick={open}
        {...stylex.props(styles.hit)}
        onPointerMove={(event) => {
          if (event.pointerType !== "mouse") return;
          const el = event.currentTarget;
          const { left, top, width, height } = el.getBoundingClientRect();
          el.style.setProperty(
            "--follow",
            `${Math.min(width - 41, Math.max(40, event.clientX - left)) - width + 41}px ${Math.min(height - 41, Math.max(176, event.clientY - top)) - height + 41}px`,
          );
        }}
        onPointerLeave={(event) => event.currentTarget.style.removeProperty("--follow")}
      >
        <span aria-hidden="true" {...stylex.props(styles.plus)}>
          <Mark kind="plus" size={18} />
        </span>
      </button>
    </article>
  );
}

export function Showcase() {
  const [active, select] = useState<number | null>(null);
  const [head, shown] = useReveal<HTMLDivElement>();
  return (
    <section id="library" {...stylex.props(column.wrap, styles.section)}>
      <div ref={head} {...stylex.props(styles.head, reveal.hidden, shown && reveal.shown)}>
        <h2 {...stylex.props(type.display, styles.title)}>
          Everything looks like <em {...stylex.props(type.accent)}>what it is.</em>
        </h2>
        <p {...stylex.props(type.body, styles.lede)}>
          Not a list of filenames. A wall of the actual things, each with its own way to open.
        </p>
      </div>
      <div {...stylex.props(styles.plates)}>
        {PLATES.map((plate, i) => (
          <Plate key={plate.id} plate={plate} open={() => select(i)} />
        ))}
      </div>
      {active !== null && (
        <Inspection plates={PLATES} index={active} dismiss={() => select(null)} />
      )}
    </section>
  );
}

const styles = stylex.create({
  section: { paddingBlock: "clamp(60px, 8vh, 110px)" },
  head: {
    display: "grid",
    justifyItems: "center",
    gap: "18px",
    textAlign: "center",
    marginBottom: "64px",
  },
  title: { maxWidth: "900px" },
  lede: { maxWidth: "520px", fontSize: "18px", color: paintColor.ink64 },
  plates: {
    display: "grid",
    gridTemplateColumns: { default: "repeat(2, minmax(0, 1fr))", [media.tablet]: "minmax(0, 1fr)" },
    gap: "20px",
  },
  plate: {
    position: "relative",
    isolation: "isolate",
    overflow: "hidden",
    height: { default: "560px", [media.tablet]: "420px" },
    borderRadius: { default: "28px", [media.tablet]: "22px" },
    color: paintColor.cream,
    scrollMarginTop: "100px",
    "--p": "0",
    "::before": {
      content: "''",
      position: "absolute",
      inset: "0 0 52%",
      zIndex: -1,
      backgroundImage: `linear-gradient(${paintColor.dusk82}, ${paintColor.dusk40} 55%, transparent)`,
    },
  },
  hit: {
    position: "absolute",
    inset: 0,
    borderWidth: 0,
    borderStyle: "none",
    padding: 0,
    backgroundColor: "transparent",
    borderRadius: "inherit",
    cursor: "zoom-in",
    zIndex: 3,
    outlineOffset: "-5px",
    outlineColor: paintColor.cream,
  },
  plus: {
    display: "grid",
    placeItems: "center",
    position: "absolute",
    right: 18,
    bottom: 18,
    width: 46,
    height: 46,
    borderRadius: 44,
    color: paintColor.ink,
    boxShadow: `0 14px 38px -10px ${paintColor.ink}`,
    backgroundColor: {
      default: paintColor.cream,
      [stylex.when.ancestor(":hover")]: paintColor.peach,
      [stylex.when.ancestor(":focus-within")]: paintColor.peach,
    },
    scale: { default: "1", [stylex.when.ancestor(":hover")]: "1.12" },
    translate: { default: "var(--follow,0 0)", [media.reduced]: "none" },
    transition: `translate .36s ${site.ease},scale .36s ${site.ease},background-color .32s`,
  },
  lift: {
    transformOrigin: "center 25%",
    transition: `transform .75s ${site.ease}`,
    transform: {
      default: null,
      [stylex.when.ancestor(":hover")]: {
        default: null,
        "@media (hover:hover) and (prefers-reduced-motion:no-preference)":
          "translateY(-12px) scale(1.025)",
      },
    },
  },
  plateWide: {
    "::before": { backgroundImage: `linear-gradient(${galleryColor.reader},transparent)` },
    gridColumn: "1 / -1",
    height: { default: "770px", [media.tablet]: "420px" },
  },
  art: {
    position: "absolute",
    inset: 0,
    zIndex: -2,
    display: "block",
    width: "100%",
    height: "100%",
    objectFit: "cover",
    transform: "scale(calc(1.18 - var(--p) * 0.14))",
  },
  copy: {
    maxWidth: "520px",
    padding: { default: "34px 36px 0", [media.tablet]: "24px 22px 0" },
  },
  copyWide: { maxWidth: "none", textAlign: "center" },
  text: {
    marginTop: "10px",
    fontSize: "16px",
    textShadow: `0 1px 12px ${paintColor.dusk80}`,
  },
  shot: {
    position: "absolute",
    left: { default: "36px", [media.tablet]: "22px" },
    right: { default: "-130px", [media.tablet]: "-150px", [media.phone]: "-250px" },
    top: { default: "196px", [media.tablet]: "178px" },
    transform: "translateY(calc((1 - var(--p)) * 90px))",
  },
  shotCropped: {
    left: { default: "28px", [media.tablet]: "18px" },
    right: { default: "28px", [media.tablet]: "18px" },
  },
  shotWide: {
    left: { default: "8%", [media.tablet]: "22px", [media.phone]: "-52%" },
    right: { default: "8%", [media.tablet]: "-150px", [media.phone]: "-21%" },
    top: { default: "164px", [media.tablet]: "178px" },
  },
  cropped: { width: "130.8%", maxWidth: "none", marginLeft: "-30.8%" },
});
