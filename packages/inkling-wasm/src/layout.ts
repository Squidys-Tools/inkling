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
  "inkling_layout_wasm",
  layoutWasmUrl,
  new URL("../wasm/inkling_layout_wasm.wasm", import.meta.url),
);

export const initLayoutWasm = async (): Promise<void> => {
  await mod.init();
};
export const isLayoutWasmReady = () => mod.ready();

/** Computes the optimal column count for `containerWidth` in Rust/WASM. */
export function computeLaneCountWasm(
  containerWidth: number,
  minLaneWidth: number,
  gap: number,
): number {
  const exports = mod.require();
  return exports.layout_compute_lane_count(containerWidth, minLaneWidth, gap);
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
): { totalHeight: number; placements: Float32Array } {
  const exports = mod.require();
  const count = heights.length;
  if (count === 0) {
    return { totalHeight: 0, placements: new Float32Array(0) };
  }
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
): Uint32Array {
  const exports = mod.require();
  const count = Math.floor(placements.length / 6);
  if (count === 0) return new Uint32Array(0);
  const inBytes = count * 6 * 4;
  const outBytes = count * 4;
  const inPtr = exports.wasm_alloc(inBytes);
  const outPtr = exports.wasm_alloc(outBytes);
  try {
    new Float32Array(exports.memory.buffer, inPtr, count * 6).set(
      placements.subarray(0, count * 6),
    );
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
