import * as stylex from "@stylexjs/stylex";
import { useNavigate } from "@tanstack/react-router";
import { useVirtualizer } from "@tanstack/react-virtual";
import { flushSync } from "react-dom";
import {
  type CSSProperties,
  type FocusEvent,
  type KeyboardEvent as ReactKeyboardEvent,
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
import { CardTabIndex } from "../cards/cardKeys.ts";
import { GradualBlur } from "./GradualBlur.tsx";
import { relayoutLanes } from "./masonryLanes.ts";
import { warmCards } from "../library/cards.ts";
import { platform } from "../desktop.ts";
import { setAppearance, useAppearance } from "../settings/appearance.ts";
import { handleCommand, modal } from "../shell/commands.ts";
import { AddTile } from "./AddTile.tsx";
import { animateArrival } from "./cardArrival.ts";
import { gridMove, moveFrom } from "./gridKeys.ts";
import { showGrid, stepFrom } from "./gridSequence.ts";
import { accumulateWheel, nextColumns, type ZoomStep, zoomKey } from "./gridZoom.ts";
import { QuickPreview } from "./QuickPreview.tsx";

const gap = 12;
const sidePadding = 14;
// Below this width a card's contents no longer fit, so the whole card is drawn smaller instead.
const designWidth = 220;
const estimatedHeight = 300;
// The first row starts below the floating search bar, and below a header when there is one.
const barHeight = 70;
const headerHeight = 84;
const pinnedHeight = 136;
// A card the keys move to clears the bottom fade by this much.
const bottomClearance = 48;

// Rows are loaded a page at a time; the next page is asked for while this many
// pixels of cards are still below the fold.
const loadAhead = 1600;
const warmAhead = 12;
// No item id has this shape, so the add tile's cell never takes a card's cached size or lane.
const addTileKey = "add-tile:";
const editable = 'input, textarea, select, [contenteditable]:not([contenteditable="false"])';
const cardSelector = '[data-bench="card"]';

// Each card's last measured height, kept across grids: a view opened again places its cards
// where they land, so it lays out once instead of once by estimate and again once measured.
// Only an estimate; a card that changed size since is measured again as usual.
const rememberedSizes = new Map<string, number>();
let rememberedColumns = 0;
// The last card zoom, so a new grid starts at it instead of restyling every card once observed.
let rememberedZoom = "1";

/** Virtualized masonry fills the moving frame. The column count is the user's Appearance
 * choice and never follows the width: CSS scales the cells as the frame resizes. Ctrl or
 * Cmd with +, - or the wheel steps through that choice, as zoom would.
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
  const { gridColumns } = useAppearance();
  const columns = Number(gridColumns);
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
    paddingStart: pinnedOffset ? pinnedHeight : header ? barHeight + headerHeight : barHeight,
    paddingEnd: 72,
    // Where a card scrolled to by key lands: below the search bar, above the bottom fade.
    scrollPaddingStart: pinnedOffset ? pinnedHeight : barHeight,
    scrollPaddingEnd: bottomClearance,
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

  // The card the grid's one Tab stop is on. A card scrolled out of the DOM hands the stop to the
  // first card drawn, so Tab always finds the grid.
  const [current, setCurrent] = useState<string | null>(null);
  const drawn = items.map((item) => ids[item.index]).filter((id) => id && id !== addTileKey);
  const tabStop = current && drawn.includes(current) ? current : drawn[0];
  // A card the keys moved to, focused once it is drawn.
  const focusing = useRef<string | null>(null);
  const cardIn = (id: string) =>
    cells.current?.querySelector<HTMLElement>(
      `${cardSelector}[data-item-id="${CSS.escape(id)}"]`,
    ) ?? null;
  useLayoutEffect(() => {
    const id = focusing.current;
    const card = id && cardIn(id);
    if (!card) return;
    focusing.current = null;
    card.focus({ preventScroll: true });
  });
  /** Scrolls to the card at once, drawing it, and focuses it. */
  const reveal = (id: string) => {
    const index = ids.indexOf(id);
    if (index < 0) return false;
    setCurrent(id);
    focusing.current = id;
    virtualizer.scrollToIndex(index, { align: "auto", onSettled: () => render() });
    render();
    return true;
  };
  const onCellsKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    const target = event.target;
    const move = gridMove(event);
    if (!move || event.defaultPrevented || !(target instanceof HTMLElement)) return;
    if (!target.matches(cardSelector)) return;
    // Arrows never scroll the grid from a card, even at its edges.
    event.preventDefault();
    const from = ids.indexOf(target.dataset.itemId ?? "");
    const placed = virtualizer.measurementsCache.map((cell, index) =>
      ids[index] === addTileKey ? null : cell,
    );
    const next = from < 0 ? null : moveFrom(placed, from, move);
    const id = next === null ? undefined : ids[next];
    if (id) reveal(id);
  };
  const onCellsFocus = (event: FocusEvent<HTMLDivElement>) => {
    const id = event.target.matches(cardSelector) ? event.target.dataset.itemId : undefined;
    if (id) setCurrent(id);
  };

  const navigate = useNavigate();
  // `refocus`: closing hands focus back to the card shown last; opening the item does not.
  const [preview, setPreview] = useState<{ id: string; open: boolean; refocus: boolean } | null>(
    null,
  );
  const openPreview = useCallback(
    (id: string) => setPreview({ id, open: true, refocus: true }),
    [],
  );
  const stepPreview = useCallback(
    (by: 1 | -1) => {
      const next = preview && stepFrom(preview.id, by);
      if (preview && next) setPreview({ ...preview, id: next });
    },
    [preview],
  );
  const closePreview = useCallback(
    () => setPreview((shown) => shown && { ...shown, open: false }),
    [],
  );

  // Both read this render's cards, so they register again after each render.
  useEffect(() => showGrid({ ids: cardIds, reveal, loadMore: onNearEnd }));
  useEffect(() =>
    handleCommand("quickPreview", () => {
      if (!scroller.current || scroller.current.closest("[inert]")) return;
      if (preview?.open) return closePreview();
      const focused = document.activeElement;
      const id =
        focused instanceof HTMLElement && focused.matches(cardSelector)
          ? focused.dataset.itemId
          : tabStop;
      if (id && ids.includes(id)) openPreview(id);
    }),
  );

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

  // Written straight to the element: the width changes on every frame of the sidebar's
  // journey, and React must not render once per pixel.
  useLayoutEffect(() => {
    const element = cells.current;
    if (!element) return;
    const observer = new ResizeObserver(([entry]) => {
      const width = (entry.contentRect.width + gap) / columns - gap;
      const zoom = Math.min(1, width / designWidth);
      rememberedZoom = String(zoom > 0 ? zoom : 1);
      if (element.style.getPropertyValue("--card-zoom") !== rememberedZoom)
        element.style.setProperty("--card-zoom", rememberedZoom);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [columns]);

  useEffect(() => {
    const element = scroller.current;
    if (!element) return;
    const zoom = (step: ZoomStep) => {
      const next = nextColumns(gridColumns, step);
      if (next !== gridColumns) setAppearance("gridColumns", next);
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
    // A page over the library makes it inert; a field keeps its own keys.
    const onKeyDown = (event: KeyboardEvent) => {
      const step = zoomKey(event, platform);
      if (!step || event.defaultPrevented || element.closest("[inert]")) return;
      if (document.activeElement?.closest(editable) || document.querySelector(modal)) return;
      event.preventDefault();
      zoom(step);
    };
    element.addEventListener("wheel", onWheel, { passive: false });
    window.addEventListener("keydown", onKeyDown);
    return () => {
      element.removeEventListener("wheel", onWheel);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [gridColumns]);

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
        {/* oxlint-disable-next-line jsx-a11y/no-static-element-interactions -- the keys move between the cards inside, which are the focusable elements. */}
        <div
          ref={cells}
          onKeyDown={onCellsKeyDown}
          onFocus={onCellsFocus}
          {...cellsProps}
          style={{ ...cellsProps.style, ...startZoom }}
        >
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
                  <CardTabIndex value={item.key === tabStop ? 0 : -1}>
                    <GridCell
                      id={ids[item.index]}
                      index={item.index - (addTile ? 1 : 0)}
                      onPreview={openPreview}
                    />
                  </CardTabIndex>
                )}
              </div>
            </div>
          ))}
        </div>
      </div>
      <GradualBlur edge="top" />
      <GradualBlur edge="bottom" />
      {preview && (
        <QuickPreview
          id={preview.id}
          open={preview.open}
          onStep={stepPreview}
          onOpen={() => {
            setPreview({ ...preview, open: false, refocus: false });
            void navigate({ to: "/item/$id", params: { id: preview.id } });
          }}
          onClose={closePreview}
          onClosed={() => {
            setPreview(null);
            if (preview.refocus) reveal(preview.id);
          }}
        />
      )}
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
