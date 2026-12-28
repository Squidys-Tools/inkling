import type { Space, SpaceColor } from "inkling-library-core";
import type { ContextMenuItem } from "inkling-library-core/desktop";
import type { KeyboardEvent, MouseEvent } from "react";
import { spaceColors } from "../library/spaces.ts";
import { kindName } from "../library/spaceNames.ts";
import { menuPoint, showContextMenu } from "../menu/contextMenu.tsx";

export type SpaceActions = {
  shuffle: () => void;
  up: () => void;
  down: () => void;
  color: (color: SpaceColor) => void;
  rename: () => void;
  delete: () => void;
};

const colorNames: Record<SpaceColor, string> = {
  blue: "Blue",
  orange: "Orange",
  green: "Green",
  pink: "Pink",
  purple: "Purple",
  yellow: "Yellow",
};

/** One menu for a Space, from its row's button, a right-click, or the compact rail's blot. */
export async function openSpaceMenu(
  event: MouseEvent<HTMLElement> | KeyboardEvent<HTMLElement>,
  space: Space,
  can: { up: boolean; down: boolean },
  actions: SpaceActions,
) {
  event.preventDefault();
  const entries: ContextMenuItem[] = [
    { type: "item", id: "shuffle", label: `Shuffle this ${kindName(space.kind)}` },
    { type: "separator" },
    { type: "item", id: "rename", label: "Rename" },
    // The menu draws these as one row of swatches; `choose` picks one by id, such as `color:green`.
    ...spaceColors.map((color): ContextMenuItem => ({
      type: "item",
      id: `color:${color}`,
      label: colorNames[color],
      checked: color === space.color,
    })),
    { type: "item", id: "up", label: "Move up", enabled: can.up },
    { type: "item", id: "down", label: "Move down", enabled: can.down },
    { type: "separator" },
    { type: "item", id: "delete", label: `Delete ${kindName(space.kind)}`, destructive: true },
  ];
  const target = event.currentTarget;
  const chosen = await showContextMenu(entries, menuPoint(event), `Actions for ${space.name}`);
  if (target.isConnected && (!document.activeElement || document.activeElement === document.body))
    target.focus({ preventScroll: true });
  if (!chosen) return;
  const color = spaceColors.find((candidate) => chosen === `color:${candidate}`);
  const { color: recolor, ...plain } = actions;
  if (color) recolor(color);
  else if (Object.hasOwn(plain, chosen)) plain[chosen as keyof typeof plain]();
}

export const opensMenu = (event: KeyboardEvent) =>
  event.key === "ContextMenu" || (event.shiftKey && event.key === "F10");
