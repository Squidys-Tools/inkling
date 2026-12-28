import { paintGooAlphaWasm } from "inkling-wasm/goo";

/** Writes only the alpha bytes (stride 4, offset 3) of an RGBA buffer `width` x gooHeight via Rust/WASM. */
export function paintGooAlpha(
  data: Uint8ClampedArray,
  width: number,
  seconds: number,
  front: number,
): void {
  paintGooAlphaWasm(data, width, seconds, front);
}
