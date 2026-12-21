import { describe, expect, test } from "bun:test";
import { gridMove, moveFrom, type Placed } from "./gridKeys.ts";

const at = (lane: number, start: number, height: number): Placed => ({
  lane,
  start,
  end: start + height,
});

// Three columns as a masonry fills them, each card going to the shortest: list order zigzags.
const masonry = [
  at(0, 0, 300),
  at(1, 0, 100),
  at(2, 0, 200),
  at(1, 110, 100),
  at(1, 220, 300),
  at(2, 210, 50),
  at(0, 310, 100),
  at(2, 270, 100),
];

describe("moveFrom", () => {
  test("Down and Up stay in the column, skipping cards of other columns between in the list", () => {
    expect(moveFrom(masonry, 1, "down")).toBe(3);
    expect(moveFrom(masonry, 3, "down")).toBe(4);
    expect(moveFrom(masonry, 0, "down")).toBe(6);
    expect(moveFrom(masonry, 6, "up")).toBe(0);
    expect(moveFrom(masonry, 4, "up")).toBe(3);
  });

  test("the ends of a column go nowhere", () => {
    expect(moveFrom(masonry, 0, "up")).toBeNull();
    expect(moveFrom(masonry, 4, "down")).toBeNull();
    expect(moveFrom(masonry, 7, "down")).toBeNull();
  });

  test("Left and Right take the card beside this one's middle", () => {
    // Card 0's middle (150) is beside card 3 (110-210), not the first card of lane 1.
    expect(moveFrom(masonry, 0, "right")).toBe(3);
    // Card 4's middle (370) is beside card 7 (270-370).
    expect(moveFrom(masonry, 4, "right")).toBe(7);
    expect(moveFrom(masonry, 5, "left")).toBe(4);
    expect(moveFrom(masonry, 1, "left")).toBe(0);
  });

  test("with nothing beside the middle, the nearest card in that column is taken", () => {
    // A middle of 455 lies below every card of lane 1, so its lowest card is nearest.
    expect(moveFrom([at(0, 400, 110), at(1, 0, 100), at(1, 110, 100)], 0, "right")).toBe(2);
  });

  test("the outer columns go no further", () => {
    expect(moveFrom(masonry, 0, "left")).toBeNull();
    expect(moveFrom(masonry, 2, "right")).toBeNull();
  });

  test("an empty column is passed over, and none past the last card's column is invented", () => {
    // Fewer cards than columns: lane 1 holds the add tile only.
    const cells = [null, at(0, 0, 200), at(2, 0, 200)];
    expect(moveFrom(cells, 1, "right")).toBe(2);
    expect(moveFrom(cells, 2, "left")).toBe(1);
    expect(moveFrom(cells, 2, "right")).toBeNull();
  });

  test("the add tile is never a stop", () => {
    const cells = [null, at(1, 0, 200), at(0, 260, 200)];
    expect(moveFrom(cells, 2, "up")).toBeNull();
    expect(moveFrom(cells, 1, "left")).toBe(2);
    expect(moveFrom(cells, 2, "first")).toBe(1);
  });

  test("Home and End go to the first and last card in the list", () => {
    expect(moveFrom(masonry, 4, "first")).toBe(0);
    expect(moveFrom(masonry, 0, "last")).toBe(7);
    expect(moveFrom([], 0, "last")).toBeNull();
  });

  test("a cell not laid out yet goes nowhere", () => {
    expect(moveFrom(masonry, 12, "down")).toBeNull();
  });
});

describe("gridMove", () => {
  const press = (
    key: string,
    mods: Partial<Record<"alt" | "ctrl" | "meta" | "shift", true>> = {},
  ) =>
    gridMove({
      key,
      altKey: mods.alt ?? false,
      ctrlKey: mods.ctrl ?? false,
      metaKey: mods.meta ?? false,
      shiftKey: mods.shift ?? false,
    });

  test("bare arrows, Home and End move", () => {
    expect(press("ArrowDown")).toBe("down");
    expect(press("Home")).toBe("first");
    expect(press("Enter")).toBeNull();
  });

  test("a modifier leaves the key to history and the system", () => {
    expect(press("ArrowLeft", { alt: true })).toBeNull();
    expect(press("End", { ctrl: true })).toBeNull();
    expect(press("ArrowDown", { shift: true })).toBeNull();
  });
});
