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
  if (move === "first") {
    for (let i = 0; i < cells.length; i++) if (cells[i]) return i;
    return null;
  }
  if (move === "last") {
    for (let i = cells.length - 1; i >= 0; i--) if (cells[i]) return i;
    return null;
  }

  const here = cells[from];
  if (!here) return null;

  if (move === "up" || move === "down") {
    const down = move === "down";
    // By position, not list order: a relaid lane can hold a later card above an earlier one.
    let bestIndex: number | null = null;
    let bestStart = down ? Infinity : -Infinity;
    for (let i = 0; i < cells.length; i++) {
      const cell = cells[i];
      if (!cell || cell.lane !== here.lane) continue;
      if (down) {
        if (cell.start > here.start && cell.start < bestStart) {
          bestStart = cell.start;
          bestIndex = i;
        }
      } else if (cell.start < here.start && cell.start > bestStart) {
        bestStart = cell.start;
        bestIndex = i;
      }
    }
    return bestIndex;
  }

  const middle = (here.start + here.end) / 2;
  const right = move === "right";
  // Find the nearest populated lane in the requested direction and its closest card in one pass.
  let bestLane = right ? Infinity : -Infinity;
  let bestIndex: number | null = null;
  let bestGap = Infinity;
  for (let i = 0; i < cells.length; i++) {
    const cell = cells[i];
    if (!cell) continue;
    const lane = cell.lane;
    if (right ? lane <= here.lane || lane > bestLane : lane >= here.lane || lane < bestLane) {
      continue;
    }
    // 0 for the card beside this one's middle, else how far the nearest edge is from it.
    const gap = Math.max(0, cell.start - middle, middle - cell.end);
    if (lane !== bestLane || gap < bestGap) {
      bestLane = lane;
      bestIndex = i;
      bestGap = gap;
    }
  }
  return bestIndex;
}
