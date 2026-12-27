type ShownGrid = {
  /** The cards in list order: Everything, a Space or search results, as far as loaded. */
  ids: readonly string[];
  /** Scrolls the card into view, rendering it, and focuses it. False when the grid lacks it. */
  reveal: (id: string) => boolean;
  /** Asks for the next page. */
  loadMore: () => void;
};

let shown: ShownGrid | null = null;
// The next page is asked for while this many cards are still ahead, so stepping never waits.
const loadAhead = 8;

/** The grid on screen. The quick preview and the item view step through its order. */
export function showGrid(grid: ShownGrid) {
  shown = grid;
  return () => {
    if (shown === grid) shown = null;
  };
}

/** The item `by` places from `id` in the grid's order; null past either end or off the grid. */
export function stepFrom(id: string, by: 1 | -1) {
  const index = shown?.ids.indexOf(id) ?? -1;
  if (!shown || index < 0) return null;
  const next = index + by;
  if (shown.ids.length - next <= loadAhead) shown.loadMore();
  return next >= 0 ? (shown.ids[next] ?? null) : null;
}

/** Brings the grid to the item's card and focuses it; false when the grid does not hold it. */
export const revealCard = (id: string) => shown?.reveal(id) ?? false;
