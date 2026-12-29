import { describe, expect, test } from "bun:test";
import {
  computeLaneCountWasm,
  initLayoutWasm,
  initSearchWasm,
  solveMasonryWasm,
  WasmDemoSearchIndex,
} from "inkling-wasm";
import { INITIAL_COLLECTIONS, INITIAL_ITEMS } from "./demoData.ts";

describe("browser live demo", () => {
  test("indexes sample library with WASM search and finds Kyoto items", async () => {
    await initSearchWasm();
    const index = WasmDemoSearchIndex.create();
    INITIAL_ITEMS.forEach((item, slot) => {
      index.upsert(
        slot,
        INITIAL_ITEMS.length - slot,
        item.title,
        [item.description, item.body ?? "", item.note, ...item.tags].join(" "),
      );
    });
    const slots = index.search("kyoto", INITIAL_ITEMS.length);
    const titles = Array.from(slots, (slot) => INITIAL_ITEMS[slot]?.title);
    expect(titles.length).toBeGreaterThanOrEqual(4);
    expect(titles).toContain("Kyoto, three days");
    expect(titles).toContain("Kiyomizu-dera wooden stage");
  });

  test("computes masonry lanes and placements for all sample items", async () => {
    await initLayoutWasm();
    const lanes = computeLaneCountWasm(960, 220, 14);
    expect(lanes).toBeGreaterThanOrEqual(3);
    const heights = new Float32Array(INITIAL_ITEMS.length).fill(220);
    const { totalHeight, placements } = solveMasonryWasm(heights, 960, lanes, 14);
    expect(totalHeight).toBeGreaterThan(220);
    expect(placements.length).toBe(INITIAL_ITEMS.length * 6);
  });

  test("defines both Piles and Trails", () => {
    expect(INITIAL_COLLECTIONS.some((c) => c.kind === "pile")).toBe(true);
    expect(INITIAL_COLLECTIONS.some((c) => c.kind === "trail")).toBe(true);
  });
});
