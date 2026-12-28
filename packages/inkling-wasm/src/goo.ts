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
  "inkling_goo_wasm",
  gooWasmUrl,
  new URL("../wasm/inkling_goo_wasm.wasm", import.meta.url),
);

export const initGooWasm = async (): Promise<void> => {
  await mod.init();
};
export const isGooWasmReady = () => mod.ready();

let scratchPtr = 0;
let scratchCap = 0;

/**
 * Computes the liquid-progress metaball alpha channel (`stride 4, offset 3`) inside Rust/WASM
 * linear memory and copies alpha bytes into `data`.
 */
export function paintGooAlphaWasm(
  data: Uint8ClampedArray,
  width: number,
  seconds: number,
  front: number,
): void {
  const exports = mod.require();
  const needed = data.length;
  if (needed === 0) return;
  if (needed > scratchCap) {
    if (scratchPtr !== 0) exports.wasm_dealloc(scratchPtr, scratchCap);
    scratchPtr = exports.wasm_alloc(needed);
    scratchCap = needed;
  }
  const written = exports.goo_paint_alpha(width, seconds, front, scratchPtr, needed);
  if (written !== needed) {
    throw new Error(`inkling_goo_wasm wrote ${written} bytes, expected ${needed}`);
  }
  const src = new Uint8Array(exports.memory.buffer, scratchPtr, needed);
  for (let i = 3; i < needed; i += 4) {
    data[i] = src[i]!;
  }
}
