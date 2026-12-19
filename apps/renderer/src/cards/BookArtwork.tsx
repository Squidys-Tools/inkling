import * as stylex from "@stylexjs/stylex";
import { type PointerEvent, useRef, useState } from "react";
import { bookColor, color, font, text } from "@inkling/ui/tokens.stylex";
import type { CardView } from "../library/cardModel.ts";
import { CardImage } from "./CardMedia.tsx";

const cloths = stylex.create({
  rust: { backgroundColor: bookColor.clothRust },
  teal: { backgroundColor: bookColor.clothTeal },
  navy: { backgroundColor: bookColor.clothNavy },
  olive: { backgroundColor: bookColor.clothOlive },
  plum: { backgroundColor: bookColor.clothPlum },
});
const clothOrder = [cloths.rust, cloths.teal, cloths.navy, cloths.olive, cloths.plum];

// The same title always gets the same cloth, so a drawn cover does not change between visits.
function clothFor(title: string) {
  let hash = 0;
  for (const char of title) hash = (hash * 31 + (char.codePointAt(0) ?? 0)) >>> 0;
  return clothOrder[hash % clothOrder.length];
}

function DrawnCover({ view, layout }: { view: CardView; layout: "grid" | "stage" }) {
  const stage = layout === "stage";
  return (
    <div {...stylex.props(styles.drawn, clothFor(view.title))}>
      <span {...stylex.props(styles.frame)} />
      <span {...stylex.props(styles.drawnTitle, stage && styles.drawnTitleStage)}>
        {view.title}
      </span>
      <span {...stylex.props(styles.rule)} />
      {view.author && (
        <span {...stylex.props(styles.drawnAuthor, stage && styles.drawnAuthorStage)}>
          {view.author}
        </span>
      )}
    </div>
  );
}

/**
 * A book card drawn as a hardcover: the cover with its hinge, a page block behind it and a glow
 * in the cover's own color. A book with no cover image gets a cloth cover set with its title.
 */
export function BookArtwork({ view, priority = false }: { view: CardView; priority?: boolean }) {
  return (
    <div {...stylex.props(styles.ground)} aria-hidden="true">
      <span {...stylex.props(styles.glow, view.glow ? styles.tinted(view.glow) : null)} />
      <div {...stylex.props(styles.book, styles.shape(view.aspectRatio))}>
        <span {...stylex.props(styles.pages)} />
        <div {...stylex.props(styles.cover)}>
          {view.image ? (
            <CardImage view={view} priority={priority} />
          ) : (
            <DrawnCover view={view} layout="grid" />
          )}
          <span {...stylex.props(styles.hinge)} />
        </div>
      </div>
    </div>
  );
}

// A hardcover's board thickness plus about 0.0025 in of paper per page, over a 9 in tall book.
// A book with no known page count is drawn at about 320 pages.
function bookDepth(pages: number | undefined) {
  if (!pages) return 0.11;
  return Math.min(0.28, Math.max(0.04, 0.02 + pages * 0.00028));
}

// A spine carries the short title and the first author's surname, as printed spines do.
const shortTitle = (title: string) => title.split(/[;:]|,\s+or\b/iu)[0]?.trim() || title;
const surname = (author: string) => author.split(",")[0]?.trim().split(/\s+/u).pop() ?? author;

/**
 * The item view's book: stood three-quarters on so its spine, set with the title and author, and
 * its thickness from the page count show. Pointing at it turns it to face the reader; dragging
 * spins it, and a double click sets it back down.
 */
export function BookStage({ view }: { view: CardView }) {
  const [facing, setFacing] = useState(false);
  const [turn, setTurn] = useState<{ x: number; y: number } | null>(null);
  const drag = useRef<{ px: number; py: number; x: number; y: number } | null>(null);
  const [dragging, setDragging] = useState(false);
  const rest = facing ? { x: 0, y: 0 } : { x: -4, y: 30 };
  const grab = (event: PointerEvent<HTMLDivElement>) => {
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { px: event.clientX, py: event.clientY, ...(turn ?? rest) };
    setDragging(true);
  };
  const spin = (event: PointerEvent<HTMLDivElement>) => {
    const from = drag.current;
    if (!from) return;
    setTurn({
      x: Math.min(35, Math.max(-35, from.x - (event.clientY - from.py) * 0.3)),
      y: from.y + (event.clientX - from.px) * 0.45,
    });
  };
  const release = () => {
    drag.current = null;
    setDragging(false);
  };
  const depth = bookDepth(view.bookPages);
  // Lengths are in units of the stage, so the book fits whatever room the item view gives it.
  const height = `min(76cqh, ${(64 / view.aspectRatio).toFixed(2)}cqw)`;
  const width = `calc(${height} * ${view.aspectRatio.toFixed(4)})`;
  const thickness = `calc(${height} * ${depth.toFixed(4)})`;
  const cloth = view.glow ? null : clothFor(view.title);
  return (
    <div
      {...stylex.props(styles.stage)}
      onPointerEnter={() => setFacing(true)}
      onPointerLeave={() => setFacing(false)}
    >
      <span {...stylex.props(styles.floor, styles.floorSize(width, thickness))} />
      <div {...stylex.props(styles.scene)} aria-hidden="true">
        <div
          {...stylex.props(
            styles.solid,
            styles.solidSize(width, height),
            facing && styles.facing,
            turn && styles.turned(turn.x, turn.y),
            dragging && styles.dragging,
          )}
          onPointerDown={grab}
          onPointerMove={spin}
          onPointerUp={release}
          onPointerCancel={release}
          onDoubleClick={() => setTurn(null)}
        >
          <div
            {...stylex.props(
              styles.face,
              cloth,
              styles.back(thickness),
              view.glow ? styles.spineColor(view.glow) : null,
            )}
          >
            {view.glow && <span {...stylex.props(styles.spineDarken)} />}
          </div>
          <span {...stylex.props(styles.face, styles.foreEdge(width, thickness))} />
          <span {...stylex.props(styles.face, styles.bottomEdge(width, height, thickness))} />
          <div
            {...stylex.props(
              styles.face,
              cloth,
              styles.spine(width, thickness),
              view.glow ? styles.spineColor(view.glow) : null,
            )}
          >
            {view.glow && <span {...stylex.props(styles.spineDarken)} />}
            <span {...stylex.props(styles.spineShading)} />
            {depth >= 0.05 && (
              <span {...stylex.props(styles.spineTitle, styles.spineType(thickness, 0.36))}>
                {shortTitle(view.title)}
              </span>
            )}
            {depth >= 0.1 && view.author && (
              <span {...stylex.props(styles.spineAuthor, styles.spineType(thickness, 0.17))}>
                {surname(view.author)}
              </span>
            )}
          </div>
          <span {...stylex.props(styles.face, styles.topEdge(width, height, thickness))} />
          <div {...stylex.props(styles.face, styles.front(thickness))}>
            {view.image ? (
              <CardImage view={view} priority />
            ) : (
              <DrawnCover view={view} layout="stage" />
            )}
            <span {...stylex.props(styles.hinge)} />
          </div>
        </div>
      </div>
    </div>
  );
}

const coverRadius = "2px 4px 4px 2px";
const turnCurve = "cubic-bezier(0.2, 0.7, 0.2, 1)";
const pageStripes = (angle: string) =>
  `repeating-linear-gradient(${angle}, ${bookColor.pageLine} 0 1px, ${bookColor.page} 1px 2px)`;

const styles = stylex.create({
  ground: {
    position: "absolute",
    inset: 0,
    display: "grid",
    placeItems: "center",
    overflow: "hidden",
    backgroundColor: color.window,
    pointerEvents: "none",
  },
  glow: {
    position: "absolute",
    inset: 0,
    backgroundImage: `radial-gradient(80% 60% at 50% 46%, ${bookColor.glow}, transparent 75%)`,
  },
  tinted: (glow: string) => ({
    backgroundImage: `radial-gradient(80% 60% at 50% 46%, ${glow}, transparent 75%)`,
    opacity: 0.42,
  }),
  book: {
    position: "relative",
    maxWidth: "82%",
    height: "86%",
  },
  shape: (ratio: number) => ({ aspectRatio: ratio }),
  // The page block peeks out on the fore edge and the bottom, as a closed hardcover's does.
  pages: {
    position: "absolute",
    top: "2px",
    left: "2px",
    right: "-4px",
    bottom: "-4px",
    borderRadius: coverRadius,
    backgroundImage: `repeating-linear-gradient(90deg, ${bookColor.pageLine} 0 1px, ${bookColor.page} 1px 2px)`,
    boxShadow: `0 14px 28px ${bookColor.drop}`,
  },
  cover: {
    position: "absolute",
    inset: 0,
    overflow: "hidden",
    borderRadius: coverRadius,
  },
  hinge: {
    position: "absolute",
    inset: 0,
    backgroundImage: `linear-gradient(90deg, ${bookColor.hingeShade} 0, ${bookColor.hingeLight} 3%, ${bookColor.hingeShade} 6%, transparent 9%)`,
  },
  drawn: {
    position: "absolute",
    inset: 0,
    display: "flex",
    flexDirection: "column",
    alignItems: "center",
    justifyContent: "center",
    gap: "10%",
    paddingInline: "14%",
    textAlign: "center",
  },
  frame: {
    position: "absolute",
    inset: "7%",
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: bookColor.foilFaint,
  },
  drawnTitle: {
    fontFamily: font.quote,
    fontSize: text.md,
    lineHeight: 1.25,
    color: bookColor.foil,
    overflowWrap: "anywhere",
    display: "-webkit-box",
    WebkitBoxOrient: "vertical",
    WebkitLineClamp: 5,
    overflow: "hidden",
  },
  drawnTitleStage: { fontSize: "26px" },
  rule: {
    width: "18%",
    height: "1px",
    flexShrink: 0,
    backgroundColor: bookColor.foilFaint,
  },
  drawnAuthor: {
    fontFamily: font.mono,
    fontSize: "8px",
    letterSpacing: "0.14em",
    textTransform: "uppercase",
    color: bookColor.foil,
    opacity: 0.85,
    display: "-webkit-box",
    WebkitBoxOrient: "vertical",
    WebkitLineClamp: 2,
    overflow: "hidden",
  },
  drawnAuthorStage: { fontSize: text.md },
  stage: {
    position: "relative",
    width: "min(100%, 720px)",
    height: "min(100%, 520px)",
    display: "grid",
    placeItems: "center",
    containerType: "size",
  },
  floor: {
    position: "absolute",
    top: "calc(50% + 36cqh)",
    left: "50%",
    height: "6cqh",
    transform: "translateX(-50%)",
    borderRadius: "50%",
    backgroundImage: `radial-gradient(closest-side, ${bookColor.floor}, transparent)`,
    filter: "blur(6px)",
    pointerEvents: "none",
  },
  floorSize: (width: string, thickness: string) => ({
    width: `calc((${width} + ${thickness}) * 1.3)`,
  }),
  scene: { perspective: "1600px" },
  solid: {
    position: "relative",
    transformStyle: "preserve-3d",
    transform: "rotateX(-4deg) rotateY(30deg)",
    transitionProperty: "transform",
    transitionDuration: { default: "700ms", "@media (prefers-reduced-motion: reduce)": "0s" },
    transitionTimingFunction: turnCurve,
    cursor: "grab",
    touchAction: "none",
    userSelect: "none",
  },
  facing: { transform: "rotateX(0deg) rotateY(0deg)" },
  turned: (x: number, y: number) => ({ transform: `rotateX(${x}deg) rotateY(${y}deg)` }),
  dragging: { transitionDuration: "0s", cursor: "grabbing" },
  solidSize: (width: string, height: string) => ({ width, height }),
  face: { position: "absolute", top: 0, left: 0, backfaceVisibility: "hidden" },
  front: (thickness: string) => ({
    width: "100%",
    height: "100%",
    overflow: "hidden",
    borderRadius: coverRadius,
    transform: `translateZ(calc(${thickness} / 2))`,
  }),
  spineColor: (glow: string) => ({ backgroundColor: glow }),
  spine: (width: string, thickness: string) => ({
    width: thickness,
    height: "100%",
    left: `calc((${width} - ${thickness}) / 2)`,
    transform: `rotateY(-90deg) translateZ(calc(${width} / 2))`,
    display: "flex",
    flexDirection: "column",
    alignItems: "center",
    justifyContent: "space-between",
    paddingBlock: "7%",
    boxSizing: "border-box",
    overflow: "hidden",
  }),
  // A cover's own color, darkened, is the cloth under its jacket; a drawn cover keeps its cloth.
  spineDarken: {
    position: "absolute",
    inset: 0,
    backgroundColor: bookColor.spineShade,
    opacity: 0.45,
  },
  spineShading: {
    position: "absolute",
    inset: 0,
    backgroundImage: `linear-gradient(90deg, ${bookColor.hingeShade}, transparent 35%, ${bookColor.hingeLight} 55%, ${bookColor.hingeShade})`,
  },
  spineType: (thickness: string, share: number) => ({
    fontSize: `min(calc(${thickness} * ${share}), 20px)`,
  }),
  spineTitle: {
    position: "relative",
    writingMode: "vertical-rl",
    fontFamily: font.quote,
    lineHeight: 1,
    color: bookColor.foil,
    whiteSpace: "nowrap",
    overflow: "hidden",
    textOverflow: "ellipsis",
    maxHeight: "64%",
  },
  spineAuthor: {
    position: "relative",
    writingMode: "vertical-rl",
    fontFamily: font.mono,
    letterSpacing: "0.16em",
    textTransform: "uppercase",
    color: bookColor.foil,
    opacity: 0.85,
    whiteSpace: "nowrap",
    overflow: "hidden",
    textOverflow: "ellipsis",
    maxHeight: "26%",
  },
  back: (thickness: string) => ({
    width: "100%",
    height: "100%",
    overflow: "hidden",
    borderRadius: "4px 2px 2px 4px",
    transform: `rotateY(180deg) translateZ(calc(${thickness} / 2))`,
  }),
  foreEdge: (width: string, thickness: string) => ({
    width: thickness,
    height: "calc(100% - 4px)",
    top: "2px",
    left: `calc((${width} - ${thickness}) / 2)`,
    transform: `rotateY(90deg) translateZ(calc(${width} / 2 - 3px))`,
    backgroundImage: pageStripes("90deg"),
  }),
  bottomEdge: (width: string, height: string, thickness: string) => ({
    width: `calc(${width} - 4px)`,
    height: thickness,
    left: "1px",
    top: `calc((${height} - ${thickness}) / 2)`,
    transform: `rotateX(-90deg) translateZ(calc(${height} / 2 - 2px))`,
    backgroundImage: pageStripes("0deg"),
  }),
  topEdge: (width: string, height: string, thickness: string) => ({
    width: `calc(${width} - 4px)`,
    height: thickness,
    left: "1px",
    top: `calc((${height} - ${thickness}) / 2)`,
    transform: `rotateX(90deg) translateZ(calc(${height} / 2 - 2px))`,
    backgroundImage: pageStripes("0deg"),
  }),
});
