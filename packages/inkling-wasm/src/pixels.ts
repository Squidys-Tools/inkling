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
  pixelsWasmUrl,
  new URL("../wasm/inkling_pixels_wasm.wasm", import.meta.url),
);

export const initPixelsWasm = () => mod.init().then((m) => m !== null);
export const isPixelsWasmReady = () => mod.ready() !== null;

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
 * pixel grid. Runs in Rust/WASM once loaded, with an exact TypeScript fallback for the first frame.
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

  const exports = mod.ready();
  if (exports) {
    ensureScratch(exports, total);
    const written = exports.pixels_fill_thresholds(
      width,
      height,
      noise,
      initialSeed,
      scratchThreshPtr,
      total,
    );
    const view = new Float32Array(exports.memory.buffer, scratchThreshPtr, written);
    out.set(view);
    return out;
  }

  // Exact fallback before WASM streaming completes.
  void mod.init();
  const safeNoise = Number.isFinite(noise) && noise > 0 ? noise : 5;
  let seed = initialSeed || 89;
  const denom = height - 1 + safeNoise;
  for (let i = 0; i < total; i++) {
    seed = (seed * 16807) % 2147483647;
    out[i] = (height - 1 - Math.floor(i / width) + (safeNoise * seed) / 2147483647) / denom;
  }
  return out;
}

/**
 * Rasterizes a pixel-dissolve frame into `outRgba` (`ImageData.data`) in one linear-memory pass.
 * Returns `true` if executed in Rust/WASM, or `false` if the TypeScript fallback ran.
 */
export function rasterizePixelDissolve(
  thresholds: Float32Array<ArrayBufferLike>,
  amount: number,
  rgbaFill: readonly [number, number, number, number],
  outRgba: Uint8ClampedArray,
): boolean {
  const pixelCount = Math.min(thresholds.length, Math.floor(outRgba.length / 4));
  if (pixelCount === 0) return false;

  const exports = mod.ready();
  if (exports) {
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
    outRgba.set(new Uint8Array(exports.memory.buffer, scratchRgbaPtr, writtenBytes));
    return true;
  }

  void mod.init();
  const [r, g, b, a] = rgbaFill;
  for (let i = 0; i < pixelCount; i++) {
    const base = i * 4;
    if (thresholds[i]! < amount) {
      outRgba[base] = r;
      outRgba[base + 1] = g;
      outRgba[base + 2] = b;
      outRgba[base + 3] = a;
    } else {
      outRgba[base] = 0;
      outRgba[base + 1] = 0;
      outRgba[base + 2] = 0;
      outRgba[base + 3] = 0;
    }
  }
  return false;
}

/**
 * Computes deterministic Knuth-hash tile wave timings in `[0, 1]` for a `columns x rows`
 * full-page pixel transition grid.
 */
export function computePageWave(columns: number, rows: number): Float32Array {
  const total = Math.max(0, Math.trunc(columns) * Math.trunc(rows));
  const out = new Float32Array(total);
  if (total === 0) return out;

  const exports = mod.ready();
  if (exports) {
    ensureScratch(exports, total);
    const written = exports.pixels_fill_page_wave(columns, rows, scratchThreshPtr, total);
    out.set(new Float32Array(exports.memory.buffer, scratchThreshPtr, written));
    return out;
  }

  void mod.init();
  for (let i = 0; i < total; i++) {
    const mixed = Math.imul(i + 1, 0x9e3779b1);
    const jitter = ((mixed ^ (mixed >>> 16)) >>> 0) / 2 ** 32;
    out[i] = (rows - 1 - Math.floor(i / columns) + jitter * 4) / (rows + 3);
  }
  return out;
}
