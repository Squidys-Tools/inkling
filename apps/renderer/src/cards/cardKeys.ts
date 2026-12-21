import { createContext, type KeyboardEvent } from "react";

/**
 * A card's Tab stop. The grid is one stop that the arrow keys move through, so it gives -1 to
 * every card but one, and to the buttons on them; a card on its own is a stop of its own.
 */
export const CardTabIndex = createContext<0 | -1>(0);

/**
 * The keyboard contract every card surface shares: events bubbling from descendants are
 * ignored, ContextMenu or Shift+F10 opens the card menu, Enter opens the item, and Space
 * previews it where a preview exists and opens it elsewhere.
 */
export function cardKeyDown(
  event: KeyboardEvent<HTMLElement>,
  {
    onOpen,
    onMenu,
    onPreview = onOpen,
  }: {
    onOpen: () => void;
    onMenu: (event: KeyboardEvent<HTMLElement>) => void;
    onPreview?: () => void;
  },
) {
  if (event.target !== event.currentTarget) return;
  if (event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey)) return onMenu(event);
  if (event.key !== "Enter" && event.key !== " ") return;
  event.preventDefault();
  if (event.key === " ") onPreview();
  else onOpen();
}
