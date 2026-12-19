import { expect, test } from "bun:test";
import { accumulateWheel, columnsFor, gridGap, minCardWidth, nextCardSize } from "./gridZoom.ts";

test("zoom steps through the Appearance card sizes and stops at either end", () => {
  expect(nextCardSize("medium", "larger")).toBe("large");
  expect(nextCardSize("medium", "smaller")).toBe("small");
  expect(nextCardSize("large", "larger")).toBe("large");
  expect(nextCardSize("small", "smaller")).toBe("small");
  expect(nextCardSize("small", "reset")).toBe("medium");
});

test("the column count follows the width, and never drops below one", () => {
  // The grid's width beside the open sidebar at 1024, 1440 and 1920 wide windows.
  expect([724, 1140, 1620].map((width) => columnsFor(width, "medium"))).toEqual([3, 4, 6]);
  expect([724, 1140, 1620].map((width) => columnsFor(width, "small"))).toEqual([3, 5, 7]);
  expect([724, 1140, 1620].map((width) => columnsFor(width, "large"))).toEqual([2, 3, 5]);
  // Each step up in size never adds a column.
  for (let width = 0; width <= 4000; width += 10)
    expect(columnsFor(width, "small")).toBeGreaterThanOrEqual(columnsFor(width, "medium"));
  // A card never falls under the minimum width while a wider one would fit.
  for (let width = minCardWidth; width <= 4000; width += 7) {
    const columns = columnsFor(width, "small");
    expect((width + gridGap) / columns - gridGap).toBeGreaterThanOrEqual(minCardWidth);
  }
  expect(columnsFor(0, "large")).toBe(1);
  expect(columnsFor(180, "small")).toBe(1);
});

test("one mouse notch is one step, and small pinch deltas add up to one", () => {
  const roll = (deltas: number[], deltaMode = 0) => {
    let travel = 0;
    const steps: string[] = [];
    for (const deltaY of deltas) {
      const result = accumulateWheel(travel, { deltaY, deltaMode });
      travel = result.travel;
      if (result.step) steps.push(result.step);
    }
    return steps;
  };
  expect(roll([100])).toEqual(["smaller"]);
  expect(roll([-100])).toEqual(["larger"]);
  expect(roll([125, 125, 125])).toEqual(["smaller", "smaller", "smaller"]);
  expect(roll([3], 1)).toEqual(["smaller"]);
  expect(roll(Array(10).fill(-4))).toEqual([]);
  expect(roll(Array(15).fill(-4))).toEqual(["larger"]);
  expect(roll([30, -30, 30])).toEqual([]);
  expect(roll([0, 0])).toEqual([]);
});
