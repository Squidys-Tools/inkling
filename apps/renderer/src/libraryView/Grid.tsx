import * as stylex from "@stylexjs/stylex";
import { useVirtualizer } from "@tanstack/react-virtual";
import { flushSync } from "react-dom";
import {
  type CSSProperties,
  type ReactNode,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useReducer,
  useRef,
  useState,
} from "react";
import { color } from "@inkling/ui/tokens.stylex";
import { GridCell } from "../cards/Card.tsx";
import { GradualBlur } from "./GradualBlur.tsx";
import { relayoutLanes } from "./masonryLanes.ts";
import { warmCards } from "../library/cards.ts";
import { setAppearance, useAppearance } from "../settings/appearance.ts";
import { handleCommand } from "../shell/commands.ts";
import { AddTile } from "./AddTile.tsx";
import { animateArrival } from "./cardArrival.ts";
import {
  accumulateWheel,
  columnsFor,
  gridGap as gap,
  nextCardSize,
  type ZoomStep,
} from "./gridZoom.ts";

const sidePadding = 14;
// Below this width a card's contents no longer fit, so the whole card is drawn smaller instead.
const designWidth = 220;
const estimatedHeight = 300;
// The first row starts below the floating search bar, and below a header when there is one.
const barHeight = 70;
const headerHeight = 84;

// Rows are loaded a page at a time; the next page is asked for while this many
// pixels of cards are still below the fold.
const loadAhead = 1600;
const warmAhead = 12;
// No item id has this shape, so the add tile's cell never takes a card's cached size or lane.
const addTileKey = "add-tile:";

// Each card's last measured height, kept across grids: a view opened again places its cards
// where they land, so it lays out once instead of once by estimate and again once measured.
// Only an estimate; a card that changed size since is measured again as usual.
const rememberedSizes = new Map<string, number>();
let rememberedColumns = 0;
// The last grid's width and card zoom, so a new grid starts at them instead of laying out twice.
let rememberedWidth = 0;
let rememberedZoom = "1";

/** Virtualized masonry fills the moving frame. The user's Appearance card size and the frame's
 * width set the column count, and CSS scales the cells between the steps. The card size
 * commands (Ctrl or Cmd with +, - and 0) or Ctrl with the wheel step the size, as zoom would.
 */
export function Grid({
  ids: cardIds,
  header,
  addTile = false,
  pinnedOffset,
  onNearEnd,
}: {
  ids: readonly string[];
  /** Scrolls with the cards, above the first row, at most headerHeight tall. */
  header?: ReactNode;
  /** Everything opens with a tile for typing a note or pasting a link. */
  addTile?: boolean;
  pinnedOffset: boolean;
  onNearEnd: () => void;
}) {
  const ids = useMemo(() => (addTile ? [addTileKey, ...cardIds] : cardIds), [addTile, cardIds]);
  const scroller = useRef<HTMLDivElement>(null);
  const cells = useRef<HTMLDivElement>(null);
  // Only the first render sets it; the observer below keeps it current without a render.
  const [startZoom] = useState(() => ({ "--card-zoom": rememberedZoom }) as CSSProperties);
  const { cardSize } = useAppearance();
  const [columns, setColumns] = useState(() => columnsFor(rememberedWidth, cardSize));
  const [, render] = useReducer((count: number) => count + 1, 0);
  const itemKey = useCallback((index: number) => ids[index], [ids]);
  if (rememberedColumns !== columns) {
    rememberedSizes.clear();
    rememberedColumns = columns;
  }
  // Sizes are cached by item id, so a list that changes anywhere keeps every measured card.
  // oxlint-disable-next-line react/incompatible-library -- The React Compiler skips Grid, which must read the mutable virtualizer on every render.
  const virtualizer = useVirtualizer({
    count: ids.length,
    getScrollElement: () => scroller.current,
    estimateSize: (index) => rememberedSizes.get(ids[index] ?? "") ?? estimatedHeight,
    getItemKey: itemKey,
    lanes: columns,
    // A card takes the shortest column once its real height is known, not by its estimate.
    laneAssignmentMode: "measured",
    // A pinned search has its own row under the bar.
    paddingStart: pinnedOffset ? 136 : header ? barHeight + headerHeight : barHeight,
    paddingEnd: 72,
    overscan: 2,
    // A cell's new height arrives in a ResizeObserver callback, whose update React renders
    // after the next paint: one frame of overlapping cards per resize. Render before it.
    onChange: (instance) => {
      if (!instance.isScrolling) queueMicrotask(() => flushSync(render));
    },
  });
  const laidOut = useRef(ids);
  useLayoutEffect(() => {
    relayoutLanes(virtualizer, laidOut.current, ids);
    laidOut.current = ids;
  }, [virtualizer, ids]);

  const items = virtualizer.getVirtualItems();
  const first = items[0]?.index ?? 0;
  const last = items.at(-1)?.index ?? 0;
  const backward = virtualizer.scrollDirection === "backward";

  // The first cards are placed by estimate until their heights are read, so they fade in once
  // measured. Read after the cells' refs have measured them: a remembered height that still
  // holds is taken without another render.
  const arrived = useRef(false);
  useLayoutEffect(() => {
    if (arrived.current) return;
    const shown = virtualizer.getVirtualItems();
    if (shown.length === 0 || !shown.every((item) => virtualizer.itemSizeCache.has(item.key)))
      return;
    arrived.current = true;
    if (scroller.current) animateArrival(scroller.current);
  });
  useEffect(
    () => () => {
      for (const [key, size] of virtualizer.itemSizeCache)
        if (typeof key === "string") rememberedSizes.set(key, size);
    },
    [virtualizer],
  );

  // The zoom is written straight to the element: the width changes on every frame of the
  // sidebar's journey, and React must not render once per pixel. Only a new column count renders.
  // Read once before paint, so a grid never shows a frame at the last grid's count.
  useLayoutEffect(() => {
    const element = cells.current;
    if (!element) return;
    const fit = (width: number) => {
      // A covered library is not laid out and reads 0 wide; it keeps its columns.
      if (width <= 0) return;
      rememberedWidth = width;
      const count = columnsFor(width, cardSize);
      setColumns(count);
      rememberedZoom = String(Math.min(1, ((width + gap) / count - gap) / designWidth));
      if (element.style.getPropertyValue("--card-zoom") !== rememberedZoom)
        element.style.setProperty("--card-zoom", rememberedZoom);
    };
    fit(element.clientWidth);
    const observer = new ResizeObserver(([entry]) => fit(entry.contentRect.width));
    observer.observe(element);
    return () => observer.disconnect();
  }, [cardSize]);

  useEffect(() => {
    const element = scroller.current;
    if (!element) return;
    // A page over the library makes it inert, and its grid keeps its size.
    const zoom = (step: ZoomStep) => {
      if (element.closest("[inert]")) return;
      const next = nextCardSize(cardSize, step);
      if (next !== cardSize) setAppearance("cardSize", next);
    };
    let travel = 0;
    // Ctrl is also what a trackpad pinch sends. Non-passive, or the browser zooms the page too.
    const onWheel = (event: WheelEvent) => {
      if (!event.ctrlKey && !event.metaKey) return;
      event.preventDefault();
      const result = accumulateWheel(travel, event);
      travel = result.travel;
      if (result.step) zoom(result.step);
    };
    element.addEventListener("wheel", onWheel, { passive: false });
    const stops = [
      handleCommand("largerCards", () => zoom("larger")),
      handleCommand("smallerCards", () => zoom("smaller")),
      handleCommand("resetCardSize", () => zoom("reset")),
    ];
    return () => {
      element.removeEventListener("wheel", onWheel);
      for (const stop of stops) stop();
    };
  }, [cardSize]);

  useEffect(() => {
    warmCards(
      (backward
        ? ids.slice(Math.max(0, first - warmAhead), first)
        : ids.slice(last + 1, last + 1 + warmAhead)
      ).filter((id) => id !== addTileKey),
    );
  }, [ids, first, last, backward]);

  // Also covers a first page shorter than the window, which cannot be scrolled to its end.
  useEffect(() => {
    const element = scroller.current;
    if (ids.length > 0 && element)
      if (element.scrollHeight - element.scrollTop - element.clientHeight < loadAhead) onNearEnd();
  }, [ids, last, onNearEnd]);

  const cellsProps = stylex.props(styles.cells(virtualizer.getTotalSize()));
  return (
    <div {...stylex.props(styles.frame)}>
      <div ref={scroller} data-bench="grid" {...stylex.props(styles.scroller)}>
        <div ref={cells} {...cellsProps} style={{ ...cellsProps.style, ...startZoom }}>
          {header && <div {...stylex.props(styles.header)}>{header}</div>}
          {items.map((item) => (
            <div
              key={item.key}
              ref={virtualizer.measureElement}
              data-index={item.index}
              {...stylex.props(styles.cell(item.lane, columns, item.start))}
            >
              <div {...stylex.props(styles.zoomed)}>
                {item.key === addTileKey ? (
                  <AddTile />
                ) : (
                  <GridCell id={ids[item.index]} index={item.index - (addTile ? 1 : 0)} />
                )}
              </div>
            </div>
          ))}
        </div>
      </div>
      <GradualBlur edge="top" />
      <GradualBlur edge="bottom" />
    </div>
  );
}

const styles = stylex.create({
  // A backdrop root with its own square fill: otherwise GradualBlur samples the black window
  // past the stage's rounded corners and smears it into all four of them.
  frame: {
    position: "absolute",
    inset: 0,
    backgroundColor: color.surface,
    willChange: "filter",
  },
  // The grid scrolls under the search bar, and GradualBlur blurs both edges.
  // The side padding sits inside the scroller so the edge cards' focus ring and hover
  // shadow are not clipped.
  scroller: {
    boxSizing: "border-box",
    width: "100%",
    height: "100%",
    overflowY: "auto",
    paddingInline: `${sidePadding}px`,
    scrollbarWidth: "none",
    // Keeps the z-indexes inside cards below the search bar and the blur; without it an
    // archived card's Restore button sits over the search pill and takes its clicks.
    isolation: "isolate",
  },
  cells: (height: number) => ({ position: "relative", width: "100%", height: `${height}px` }),
  header: {
    position: "absolute",
    top: `${barHeight}px`,
    left: 0,
    right: 0,
    height: `${headerHeight}px`,
  },
  zoomed: { zoom: "var(--card-zoom, 1)" },
  cell: (lane: number, columns: number, top: number) => ({
    position: "absolute",
    top: 0,
    left: `calc(${lane} * (100% + ${gap}px) / ${columns})`,
    width: `calc((100% + ${gap}px) / ${columns} - ${gap}px)`,
    transform: `translateY(${top}px)`,
  }),
});
