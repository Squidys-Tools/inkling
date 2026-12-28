import { describe, expect, it } from "bun:test";
import {
  computePageWave,
  computePixelThresholds,
  initPixelsWasm,
  isPixelsWasmReady,
  rasterizePixelDissolve,
} from "./pixels.ts";
import { WasmFigureHandle, initMascotWasm, isMascotWasmReady } from "./mascot.ts";
import { initGooWasm, isGooWasmReady, paintGooAlphaWasm } from "./goo.ts";
import {
  computeLaneCountWasm,
  initLayoutWasm,
  isLayoutWasmReady,
  solveMasonryWasm,
  visibleIndicesWasm,
} from "./layout.ts";
import { WasmDemoSearchIndex, initSearchWasm, isSearchWasmReady } from "./search.ts";

describe("inkling-wasm modules", () => {
  it("loads inkling_pixels_wasm and rasterizes pixel dissolve + page waves", async () => {
    expect(await initPixelsWasm()).toBe(true);
    expect(isPixelsWasmReady()).toBe(true);

    const thresholds = computePixelThresholds(20, 10, 5, 89);
    expect(thresholds.length).toBe(200);
    for (const v of thresholds) {
      expect(v).toBeGreaterThanOrEqual(0);
      expect(v).toBeLessThanOrEqual(1);
    }

    const rgba = new Uint8ClampedArray(200 * 4);
    expect(rasterizePixelDissolve(thresholds, 0.5, [15, 23, 42, 255], rgba)).toBe(true);
    let filled = 0;
    for (let i = 3; i < rgba.length; i += 4) {
      if (rgba[i] === 255) filled++;
    }
    expect(filled).toBeGreaterThan(20);
    expect(filled).toBeLessThan(180);

    const wave = computePageWave(18, 10);
    expect(wave.length).toBe(180);
    expect(wave[0]).toBeGreaterThan(0.5);
  });

  it("loads inkling_mascot_wasm and samples exact Blot frames", async () => {
    expect(await initMascotWasm()).toBe(true);
    expect(isMascotWasmReady()).toBe(true);

    const handle = WasmFigureHandle.tryCreate("inkling-drift-faced", "curieux");
    expect(handle).not.toBeNull();
    const frame = handle!.sample(0.5);
    expect(frame).not.toBeNull();
    expect(frame!.body.length).toBe(128);
    expect(frame!.eyes.length).toBeGreaterThanOrEqual(1);
    expect(frame!.notif).toBeNull();

    handle!.setState("notify", 0.5);
    const notifyFrame = handle!.sample(1.1);
    expect(notifyFrame?.notif).not.toBeNull();
    expect(notifyFrame?.notch).not.toBeNull();
    handle!.dispose();
  });

  it("loads inkling_goo_wasm and paints metaball alpha channel", async () => {
    expect(await initGooWasm()).toBe(true);
    expect(isGooWasmReady()).toBe(true);

    const width = 200;
    const rgba = new Uint8ClampedArray(width * 44 * 4);
    expect(paintGooAlphaWasm(rgba, width, 1.25, 100)).toBe(true);
    // Far behind the front is solid ink (255), far ahead is empty (0).
    expect(rgba[22 * width * 4 + 5 * 4 + 3]).toBe(255);
    expect(rgba[22 * width * 4 + 190 * 4 + 3]).toBe(0);
  });

  it("loads inkling_layout_wasm and solves masonry placements + viewport culling", async () => {
    expect(await initLayoutWasm()).toBe(true);
    expect(isLayoutWasmReady()).toBe(true);

    expect(computeLaneCountWasm(1200, 260, 16)).toBe(4);
    const heights = new Float32Array([200, 320, 180, 260, 240, 190]);
    const solved = solveMasonryWasm(heights, 1200, 3, 16);
    expect(solved).not.toBeNull();
    expect(solved!.totalHeight).toBeGreaterThan(350);
    expect(solved!.placements.length).toBe(36);

    const visible = visibleIndicesWasm(solved!.placements, 0, 250, 40);
    expect(visible).not.toBeNull();
    expect(visible!.length).toBeGreaterThanOrEqual(3);
  });

  it("loads inkling_search_wasm and performs BM25 + typo-tolerant search", async () => {
    expect(await initSearchWasm()).toBe(true);
    expect(isSearchWasmReady()).toBe(true);

    const index = WasmDemoSearchIndex.tryCreate();
    expect(index).not.toBeNull();
    index!.upsert(1, 0, "Japanese architecture", "japanese timber architecture pavilions");
    index!.upsert(2, 1, "Coffee recipe", "pour over coffee beans");
    index!.upsert(3, 2, "Notes on coffee", "coffee coffee espresso");

    const exact = index!.search("coffee", 10);
    expect(Array.from(exact)).toEqual([3, 2]);

    const typo = index!.search("archtiecture", 10);
    expect(Array.from(typo)).toEqual([1]);

    index!.dispose();
  });
});
