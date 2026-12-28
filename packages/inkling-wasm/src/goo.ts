import gooWasmUrl from "../wasm/inkling_goo_wasm.wasm?url";
import { createWasmModule, type WasmMemoryExports } from "./loader.ts";

interface GooExports extends WasmMemoryExports {
  goo_paint_alpha(
    width: number,
    seconds: number,
    front: number,
    rgbaPtr: number,
    rgbaLen: number,
  ): number;
}

const mod = createWasmModule<GooExports>(
  gooWasmUrl,
  new URL("../wasm/inkling_goo_wasm.wasm", import.meta.url),
);

export const initGooWasm = () => mod.init().then((m) => m !== null);
export const isGooWasmReady = () => mod.ready() !== null;

let scratchPtr = 0;
let scratchCap = 0;

/**
 * Computes the liquid-progress metaball alpha channel (`stride 4, offset 3`) inside Rust/WASM
 * linear memory and copies alpha bytes into `data`. Returns `true` if WASM ran.
 */
export function paintGooAlphaWasm(
  data: Uint8ClampedArray,
  width: number,
  seconds: number,
  front: number,
): boolean {
  const exports = mod.ready();
  if (!exports) {
    void mod.init();
    return false;
  }
  const needed = data.length;
  if (needed === 0) return true;
  if (needed > scratchCap) {
    if (scratchPtr !== 0) exports.wasm_dealloc(scratchPtr, scratchCap);
    scratchPtr = exports.wasm_alloc(needed);
    scratchCap = needed;
  }
  const written = exports.goo_paint_alpha(width, seconds, front, scratchPtr, needed);
  if (written !== needed) return false;
  const src = new Uint8Array(exports.memory.buffer, scratchPtr, needed);
  for (let i = 3; i < needed; i += 4) {
    data[i] = src[i]!;
  }
  return true;
}
