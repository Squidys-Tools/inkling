import { createAtom, useSelector } from "@tanstack/react-store";

const carried = createAtom<readonly string[] | null>(null);
let listening: AbortController | null = null;

/** The items a drag from the grid carries while it is in flight, or null. */
export const carriedItems = () => carried.get();

/** Whether this item is in flight, so its card fades until the drag ends. */
export const useCarried = (id: string) => useSelector(carried, (ids) => ids?.includes(id) ?? false);

/**
 * On the desktop a card's drag is main's system file drag, which comes back as plain files:
 * this marks them as the window's own items. It ends on a drop, dragend, blur, or a pointer
 * event once the drag was seen: a system drag swallows pointer events while it runs.
 */
export function carryItems(ids: readonly string[], target: Window = window) {
  endCarry();
  carried.set(ids);
  const controller = new AbortController();
  listening = controller;
  const options = { signal: controller.signal };
  let seen = false;
  target.addEventListener("dragover", () => (seen = true), options);
  target.addEventListener("pointermove", () => seen && endCarry(), options);
  for (const type of ["drop", "dragend", "pointerdown", "blur"])
    target.addEventListener(type, endCarry, options);
}

export function endCarry() {
  listening?.abort();
  listening = null;
  if (carried.get() !== null) carried.set(null);
}
