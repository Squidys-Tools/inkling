import { computeLaneCountWasm, initLayoutWasm } from "inkling-wasm/layout";
import { type Appearance, parseAppearance } from "../settings/appearanceModel.ts";

if (typeof window !== "undefined") void initLayoutWasm();

type CardSize = Appearance["cardSize"];
export type ZoomStep = "larger" | "smaller" | "reset";

export const gridGap = 12;

// The width each size aims a card at. Medium fits four in a row beside the sidebar at 1440.
const cardWidths: Record<CardSize, number> = { small: 190, medium: 260, large: 340 };
const order: readonly CardSize[] = ["small", "medium", "large"];

// No card is laid out narrower than this while a wider one fits: below it a card's words get
// too small to read, so the grid draws the whole cell smaller instead.
export const minCardWidth = 216;

/**
 * As many columns as come closest to the size's width, so cards land within a third of it,
 * but never so many that a card falls under the minimum width.
 */
export function columnsFor(width: number, size: CardSize) {
  const near = Math.round((width + gridGap) / (cardWidths[size] + gridGap));
  const most = computeLaneCountWasm(width, minCardWidth, gridGap);
  return Math.max(1, Math.min(near, most));
}

/** Zooming steps through the Appearance sizes, so Settings always shows the grid's real size. */
export function nextCardSize(current: CardSize, step: ZoomStep): CardSize {
  if (step === "reset") return parseAppearance(null).cardSize;
  const index = order.indexOf(current) + (step === "larger" ? 1 : -1);
  return order[Math.min(order.length - 1, Math.max(0, index))] ?? current;
}

// A mouse notch is about 100px and a trackpad pinch many small deltas: each is one step.
const travelPerStep = 50;
const lineHeight = 40;
const pageHeight = 800;

/** Adds one wheel event to the travel so far; a step spends it all, and turning back starts over. */
export function accumulateWheel(
  travel: number,
  event: Pick<WheelEvent, "deltaY" | "deltaMode">,
): { travel: number; step: ZoomStep | null } {
  const pixels =
    event.deltaY * (event.deltaMode === 1 ? lineHeight : event.deltaMode === 2 ? pageHeight : 1);
  if (pixels === 0) return { travel, step: null };
  const total = Math.sign(pixels) === Math.sign(travel) ? travel + pixels : pixels;
  if (Math.abs(total) < travelPerStep) return { travel: total, step: null };
  return { travel: 0, step: total > 0 ? "smaller" : "larger" };
}
