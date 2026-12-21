import { createAtom, useSelector } from "@tanstack/react-store";

/**
 * The cards picked in the grid on screen. `anchor` is where a range starts: the last card
 * toggled, or the first one Shift reached from. Selection belongs to one view: a new scope or
 * search starts with none, and a card that leaves the view leaves the selection.
 */
export type Selection = { ids: ReadonlySet<string>; anchor: string | null };

export const noSelection: Selection = { ids: new Set(), anchor: null };

/** Ctrl or Cmd-click: adds or takes out one card, and ranges start from it next. */
export function toggled(state: Selection, id: string): Selection {
  const ids = new Set(state.ids);
  if (!ids.delete(id)) ids.add(id);
  return { ids, anchor: id };
}

/**
 * Shift-click or Shift with an arrow: the cards from the anchor to `to` in the grid's order,
 * which replace the selection, or join it with `keep` (Ctrl or Cmd held too). With no anchor
 * in view, the range starts at `from`, else at `to` itself. The anchor stays put, so the next
 * Shift move grows or shrinks the same range.
 */
export function ranged(
  state: Selection,
  order: readonly string[],
  to: string,
  { from, keep = false }: { from?: string | null; keep?: boolean } = {},
): Selection {
  const end = order.indexOf(to);
  if (end < 0) return state;
  const anchor = [state.anchor, from].find((id) => id != null && order.includes(id)) ?? to;
  const start = order.indexOf(anchor);
  const range = order.slice(Math.min(start, end), Math.max(start, end) + 1);
  return { ids: new Set(keep ? [...state.ids, ...range] : range), anchor };
}

/** Keeps the cards still in view, in the same object when nothing left. */
export function pruned(state: Selection, order: readonly string[]): Selection {
  if (state.ids.size === 0) return state;
  const shown = new Set(order);
  const ids = new Set([...state.ids].filter((id) => shown.has(id)));
  const anchor = state.anchor !== null && shown.has(state.anchor) ? state.anchor : null;
  return ids.size === state.ids.size && anchor === state.anchor ? state : { ids, anchor };
}

/** The selected ids in the grid's order, which bulk actions and undo keep. */
export const inOrder = (state: Selection, order: readonly string[]) =>
  state.ids.size === 0 ? [] : order.filter((id) => state.ids.has(id));

export const selection = createAtom<Selection>(noSelection);

export const clearSelection = () => {
  if (selection.get().ids.size > 0) selection.set(noSelection);
};

export const useIsSelected = (id: string) => useSelector(selection, (state) => state.ids.has(id));
