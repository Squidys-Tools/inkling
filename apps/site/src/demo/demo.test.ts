import { describe, expect, test } from "bun:test";
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";

const demoDir = resolve(import.meta.dir, "../../../../packages/inkling-wasm/demo");

describe("Rust/WASM Rune browser demo", () => {
  test("ships generated wasm-bindgen JS bindings and valid WebAssembly binary", () => {
    const jsPath = resolve(demoDir, "inkling_demo_wasm.js");
    const wasmPath = resolve(demoDir, "inkling_demo_wasm_bg.wasm");
    expect(existsSync(jsPath)).toBe(true);
    expect(existsSync(wasmPath)).toBe(true);

    const js = readFileSync(jsPath, "utf8");
    expect(js).toContain("export function mount_rune_island");

    const header = readFileSync(wasmPath).subarray(0, 4);
    expect(Array.from(header)).toEqual([0x00, 0x61, 0x73, 0x6d]);

    for (const face of ["Inter-Regular.ttf", "Inter-Medium.ttf", "Inter-SemiBold.ttf"]) {
      const fontPath = resolve(demoDir, face);
      expect(existsSync(fontPath)).toBe(true);
      expect(readFileSync(fontPath).byteLength).toBeGreaterThan(10_000);
    }
  });
});
