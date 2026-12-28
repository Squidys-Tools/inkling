import layoutWasmUrl from "../wasm/inkling_layout_wasm.wasm?url";
import { createWasmModule, type WasmMemoryExports } from "./loader.ts";

interface LayoutExports extends WasmMemoryExports {
  layout_compute_lane_count(containerWidth: number, minLaneWidth: number, gap: number): number;
  layout_solve_masonry(
    heightsPtr: number,
    count: number,
    containerWidth: number,
    lanes: number,
    gap: number,
    outPtr: number,
    outLen: number,
  ): number;
  layout_visible_indices(
    placementsPtr: number,
    count: number,
    scrollTop: number,
    viewportHeight: number,
    overscan: number,
    outPtr: number,
    outLen: number,
  ): number;
}

const mod = createWasmModule<LayoutExports>(
  layoutWasmUrl,
  new URL("../wasm/inkling_layout_wasm.wasm", import.meta.url),
);

export const initLayoutWasm = () => mod.init().then((m) => m !== null);
export const isLayoutWasmReady = () => mod.ready() !== null;

/** Computes the optimal column count for `containerWidth` in Rust/WASM (or JS fallback). */
export function computeLaneCountWasm(
  containerWidth: number,
  minLaneWidth: number,
  gap: number,
): number {
  const exports = mod.ready();
  if (exports) {
    return exports.layout_compute_lane_count(containerWidth, minLaneWidth, gap);
  }
  void mod.init();
  if (
    !Number.isFinite(containerWidth) ||
    !Number.isFinite(minLaneWidth) ||
    containerWidth <= 0 ||
    minLaneWidth <= 0
  ) {
    return 1;
  }
  const safeGap = Number.isFinite(gap) ? Math.max(0, gap) : 0;
  return Math.max(1, Math.min(16, Math.floor((containerWidth + safeGap) / (minLaneWidth + safeGap))));
}

/**
 * Solves shortest-column masonry placement in Rust/WASM, returning packed placements
 * `[index, lane, x, y, width, height]` (6 floats per card) and total height.
 */
export function solveMasonryWasm(
  heights: Float32Array,
  containerWidth: number,
  lanes: number,
  gap: number,
): { totalHeight: number; placements: Float32Array } | null {
  const exports = mod.ready();
  if (!exports || heights.length === 0) {
    if (!exports) void mod.init();
    return null;
  }
  const count = heights.length;
  const inBytes = count * 4;
  const outFloats = count * 6;
  const outBytes = outFloats * 4;
  const inPtr = exports.wasm_alloc(inBytes);
  const outPtr = exports.wasm_alloc(outBytes);
  try {
    new Float32Array(exports.memory.buffer, inPtr, count).set(heights);
    const totalHeight = exports.layout_solve_masonry(
      inPtr,
      count,
      containerWidth,
      lanes,
      gap,
      outPtr,
      outFloats,
    );
    const placements = new Float32Array(outFloats);
    placements.set(new Float32Array(exports.memory.buffer, outPtr, outFloats));
    return { totalHeight, placements };
  } finally {
    exports.wasm_dealloc(inPtr, inBytes);
    exports.wasm_dealloc(outPtr, outBytes);
  }
}

/** Culls a packed placement buffer to cards intersecting `[scrollTop - overscan, scrollTop + viewportHeight + overscan]`. */
export function visibleIndicesWasm(
  placements: Float32Array,
  scrollTop: number,
  viewportHeight: number,
  overscan: number,
): Uint32Array | null {
  const exports = mod.ready();
  const count = Math.floor(placements.length / 6);
  if (!exports || count === 0) {
    if (!exports) void mod.init();
    return null;
  }
  const inBytes = count * 6 * 4;
  const outBytes = count * 4;
  const inPtr = exports.wasm_alloc(inBytes);
  const outPtr = exports.wasm_alloc(outBytes);
  try {
    new Float32Array(exports.memory.buffer, inPtr, count * 6).set(placements.subarray(0, count * 6));
    const visibleCount = exports.layout_visible_indices(
      inPtr,
      count,
      scrollTop,
      viewportHeight,
      overscan,
      outPtr,
      count,
    );
    const result = new Uint32Array(visibleCount);
    result.set(new Uint32Array(exports.memory.buffer, outPtr, visibleCount));
    return result;
  } finally {
    exports.wasm_dealloc(inPtr, inBytes);
    exports.wasm_dealloc(outPtr, outBytes);
  }
}
