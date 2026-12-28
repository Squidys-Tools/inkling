import pixelsWasmUrl from "../wasm/inkling_pixels_wasm.wasm?url";
import { createWasmModule, type WasmMemoryExports } from "./loader.ts";

interface PixelsExports extends WasmMemoryExports {
  pixels_fill_thresholds(
    width: number,
    height: number,
    noise: number,
    seed: number,
    outPtr: number,
    outLen: number,
  ): number;
  pixels_rasterize_rgba(
    threshPtr: number,
    threshLen: number,
    amount: number,
    r: number,
    g: number,
    b: number,
    a: number,
    outPtr: number,
    outLen: number,
  ): number;
  pixels_fill_page_wave(columns: number, rows: number, outPtr: number, outLen: number): number;
}

const mod = createWasmModule<PixelsExports>(
  "inkling_pixels_wasm",
  pixelsWasmUrl,
  new URL("../wasm/inkling_pixels_wasm.wasm", import.meta.url),
);

export const initPixelsWasm = async (): Promise<void> => {
  await mod.init();
};
export const isPixelsWasmReady = () => mod.ready();

// Persistent linear-memory scratch buffers for zero-GC per-frame pixel dissolve rasterization.
let scratchThreshPtr = 0;
let scratchThreshCap = 0;
let scratchRgbaPtr = 0;
let scratchRgbaCap = 0;

function ensureScratch(exports: PixelsExports, pixelCount: number) {
  if (pixelCount > scratchThreshCap) {
    if (scratchThreshPtr !== 0) exports.wasm_dealloc(scratchThreshPtr, scratchThreshCap * 4);
    const next = Math.max(pixelCount, 256);
    scratchThreshPtr = exports.wasm_alloc(next * 4);
    scratchThreshCap = next;
  }
  const rgbaBytes = pixelCount * 4;
  if (rgbaBytes > scratchRgbaCap) {
    if (scratchRgbaPtr !== 0) exports.wasm_dealloc(scratchRgbaPtr, scratchRgbaCap);
    const next = Math.max(rgbaBytes, 1024);
    scratchRgbaPtr = exports.wasm_alloc(next);
    scratchRgbaCap = next;
  }
}

/**
 * Generates deterministic Park-Miller dissolve thresholds in `[0, 1]` for a `width x height`
 * pixel grid in Rust/WASM.
 */
export function computePixelThresholds(
  width: number,
  height: number,
  noise = 5,
  initialSeed = 89,
): Float32Array {
  const total = Math.max(0, Math.trunc(width) * Math.trunc(height));
  const out = new Float32Array(total);
  if (total === 0) return out;

  const exports = mod.require();
  ensureScratch(exports, total);
  const written = exports.pixels_fill_thresholds(
    width,
    height,
    noise,
    initialSeed,
    scratchThreshPtr,
    total,
  );
  if (written !== total) {
    throw new Error(`inkling_pixels_wasm wrote ${written} thresholds, expected ${total}`);
  }
  out.set(new Float32Array(exports.memory.buffer, scratchThreshPtr, written));
  return out;
}

/**
 * Rasterizes a pixel-dissolve frame into `outRgba` (`ImageData.data`) in one linear-memory pass
 * inside Rust/WASM.
 */
export function rasterizePixelDissolve(
  thresholds: Float32Array<ArrayBufferLike>,
  amount: number,
  rgbaFill: readonly [number, number, number, number],
  outRgba: Uint8ClampedArray,
): void {
  const pixelCount = Math.min(thresholds.length, Math.floor(outRgba.length / 4));
  if (pixelCount === 0) return;

  const exports = mod.require();
  ensureScratch(exports, pixelCount);
  new Float32Array(exports.memory.buffer, scratchThreshPtr, pixelCount).set(
    thresholds.subarray(0, pixelCount),
  );
  const writtenBytes = exports.pixels_rasterize_rgba(
    scratchThreshPtr,
    pixelCount,
    amount,
    rgbaFill[0],
    rgbaFill[1],
    rgbaFill[2],
    rgbaFill[3],
    scratchRgbaPtr,
    pixelCount * 4,
  );
  if (writtenBytes !== pixelCount * 4) {
    throw new Error(`inkling_pixels_wasm wrote ${writtenBytes} bytes, expected ${pixelCount * 4}`);
  }
  outRgba.set(new Uint8Array(exports.memory.buffer, scratchRgbaPtr, writtenBytes));
}

/**
 * Computes deterministic Knuth-hash tile wave timings in `[0, 1]` for a `columns x rows`
 * full-page pixel transition grid in Rust/WASM.
 */
export function computePageWave(columns: number, rows: number): Float32Array {
  const total = Math.max(0, Math.trunc(columns) * Math.trunc(rows));
  const out = new Float32Array(total);
  if (total === 0) return out;

  const exports = mod.require();
  ensureScratch(exports, total);
  const written = exports.pixels_fill_page_wave(columns, rows, scratchThreshPtr, total);
  if (written !== total) {
    throw new Error(`inkling_pixels_wasm wrote ${written} wave timings, expected ${total}`);
  }
  out.set(new Float32Array(exports.memory.buffer, scratchThreshPtr, written));
  return out;
}
