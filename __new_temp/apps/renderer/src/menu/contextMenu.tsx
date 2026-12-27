import type { ContextMenuItem } from "inkling-library-core/desktop";
import { createAtom, useSelector } from "@tanstack/react-store";
import { lazy, Suspense } from "react";
import { commandList } from "../libraryView/commandMode.ts";

export type OpenMenu = {
  items: ContextMenuItem[];
  label: string;
  x: number;
  y: number;
  returnFocus: HTMLElement | null;
  resolve: (id: string | null) => void;
} & MenuPlacement;

type MenuPlacement = {
  /** Opens above the point, 8px clear of a control under it, instead of below. */
  above?: boolean;
  /** An opaque surface, for a menu over glass, so the screen keeps to three blurred layers. */
  opaque?: boolean;
};

const openMenu = createAtom<OpenMenu | null>(null);

const loadMenu = () => import("./OpenContextMenu.tsx");
const OpenContextMenu = lazy(() =>
  loadMenu().then((module) => ({ default: module.OpenContextMenu })),
);

/** Fetches the menu's code ahead of the first right-click, which would otherwise wait on it. */
export const preloadContextMenu = () => void loadMenu();

/** Native and preview share presentation; callers retain their real action APIs. */
export function showContextMenu(
  items: ContextMenuItem[],
  at: { x: number; y: number },
  label = "Item actions",
  placement: MenuPlacement = {},
) {
  openMenu.get()?.resolve(null);
  const returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  return new Promise<string | null>((resolve) =>
    openMenu.set({ items, label, ...at, ...placement, returnFocus, resolve }),
  );
}

export function closeContextMenu(menu: OpenMenu, id: string | null) {
  // A replaced menu's delayed dismissal must not settle the newer menu.
  if (openMenu.get() !== menu) return;
  openMenu.set(null);
  menu.resolve(id);
}

export const currentMenu = () => openMenu.get();

/**
 * Picks an enabled item of the open menu, as a click on it would. With no menu open, picks a
 * row of the search field's command list, which the window state reports as the menu.
 */
export function chooseMenuItem(id: string) {
  const menu = openMenu.get();
  if (!menu) return commandList.get()?.choose(id);
  if (menu.items.some((item) => item.type === "item" && item.id === id && item.enabled !== false))
    closeContextMenu(menu, id);
}

export function menuPoint(event: { clientX?: number; clientY?: number; currentTarget: Element }) {
  if (event.clientX || event.clientY) return { x: event.clientX ?? 0, y: event.clientY ?? 0 };
  const rect = event.currentTarget.getBoundingClientRect();
  return { x: rect.left + 16, y: rect.top + 16 };
}

export function ContextMenuLayer() {
  const menu = useSelector(openMenu);
  return menu ? (
    <Suspense>
      <OpenContextMenu menu={menu} />
    </Suspense>
  ) : null;
}
