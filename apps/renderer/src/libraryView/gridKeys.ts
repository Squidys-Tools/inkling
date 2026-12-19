/** Where a cell sits in the masonry: its column and its top and bottom in the grid. */
export type Placed = { lane: number; start: number; end: number };

export type GridMove = "up" | "down" | "left" | "right" | "first" | "last";

const moves: Record<string, GridMove> = {
  ArrowUp: "up",
  ArrowDown: "down",
  ArrowLeft: "left",
  ArrowRight: "right",
  Home: "first",
  End: "last",
};

/** The move a bare key asks for. A modifier leaves it alone: Alt+Left is Back. */
export const gridMove = (event: {
  key: string;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
}): GridMove | null =>
  event.altKey || event.ctrlKey || event.metaKey || event.shiftKey
    ? null
    : (moves[event.key] ?? null);

/**
 * The card a key moves to from the card at `from`, by where cards sit, not by list order: in a
 * masonry the next card in the list is often in another column. Up and Down stay in the column,
 * Left and Right take the card beside this one's middle in the nearest column that has cards.
 * Cells that are null (the add tile) are never chosen. Null when nothing lies that way.
 */
export function moveFrom(
  cells: readonly (Placed | null | undefined)[],
  from: number,
  move: GridMove,
): number | null {
  const cards = cells.flatMap((cell, index) => (cell ? [{ ...cell, index }] : []));
  if (move === "first") return cards[0]?.index ?? null;
  if (move === "last") return cards.at(-1)?.index ?? null;
  const here = cells[from];
  if (!here) return null;

  if (move === "up" || move === "down") {
    const down = move === "down";
    // By position, not list order: a relaid lane can hold a later card above an earlier one.
    const ahead = cards
      .filter(
        (card) =>
          card.lane === here.lane && (down ? card.start > here.start : card.start < here.start),
      )
      .sort((a, b) => (down ? a.start - b.start : b.start - a.start));
    return ahead[0]?.index ?? null;
  }

  const middle = (here.start + here.end) / 2;
  const lanes = new Set(cards.map((card) => card.lane));
  const step = move === "right" ? 1 : -1;
  const last = Math.max(...lanes);
  for (let lane = here.lane + step; lane >= 0 && lane <= last; lane += step) {
    if (!lanes.has(lane)) continue;
    let best: (Placed & { index: number }) | null = null;
    let bestGap = Infinity;
    for (const card of cards) {
      if (card.lane !== lane) continue;
      // 0 for the card beside this one's middle, else how far the nearest edge is from it.
      const gap = Math.max(0, card.start - middle, middle - card.end);
      if (gap < bestGap) {
        best = card;
        bestGap = gap;
      }
    }
    return best?.index ?? null;
  }
  return null;
}
