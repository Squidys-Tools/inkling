import mascotWasmUrl from "../wasm/inkling_mascot_wasm.wasm?url";
import { createWasmModule, type WasmMemoryExports } from "./loader.ts";

export const FIGURE_SAMPLES = 64;
export const FIGURE_FRAME_FLOATS = FIGURE_SAMPLES * 2 + 1 + 2 * 13 + 8;

interface MascotExports extends WasmMemoryExports {
  figure_new(stateId: number, exprId: number): number;
  figure_free(ptr: number): void;
  figure_set_state(ptr: number, stateId: number, now: number): void;
  figure_set_expression(ptr: number, exprId: number, now: number): void;
  figure_set_look(
    ptr: number,
    hasLook: number,
    yaw: number,
    pitch: number,
    mix: number,
    wander: number,
    now: number,
  ): void;
  figure_sample(ptr: number, now: number, outPtr: number, outLen: number): number;
}

const mod = createWasmModule<MascotExports>(
  "inkling_mascot_wasm",
  mascotWasmUrl,
  new URL("../wasm/inkling_mascot_wasm.wasm", import.meta.url),
);

export const initMascotWasm = async (): Promise<void> => {
  await mod.init();
};
export const isMascotWasmReady = () => mod.ready();

export const FIGURE_STATE_IDS: Record<string, number> = {
  idle: 0,
  notify: 1,
  "inkling-sway": 2,
  "inkling-drift": 3,
  "inkling-drift-faced": 4,
};

export const FIGURE_EXPRESSION_IDS: Record<string, number> = {
  neutre: 0,
  attentif: 1,
  surpris: 2,
  excite: 3,
  heureux: 4,
  hilare: 5,
  colere: 6,
  triste: 7,
  effraye: 8,
  mefiant: 9,
  confus: 10,
  curieux: 11,
  fier: 12,
  timide: 13,
  blase: 14,
  somnolent: 15,
};

export interface WasmFigureFrame {
  body: Float64Array;
  eyes: Array<{
    m: [number, number, number, number, number, number];
    w: number;
    h: number;
    alpha: number;
    bounds: { left: number; top: number; right: number; bottom: number };
  }>;
  notif: { x: number; y: number; r: number } | null;
  notch: { x: number; y: number; r: number } | null;
}

let sharedOutPtr = 0;

function ensureOutBuffer(exports: MascotExports): number {
  if (sharedOutPtr === 0) {
    sharedOutPtr = exports.wasm_alloc(FIGURE_FRAME_FLOATS * 8);
  }
  return sharedOutPtr;
}

const registry =
  typeof FinalizationRegistry !== "undefined"
    ? new FinalizationRegistry<number>((ptr) => {
        if (mod.ready() && ptr !== 0) mod.require().figure_free(ptr);
      })
    : null;

/**
 * Wraps a native Rust/WASM `FigureEngine` instance with zero-allocation sampling.
 */
export class WasmFigureHandle {
  private ptr: number;

  private constructor(ptr: number) {
    this.ptr = ptr;
    registry?.register(this, ptr, this);
  }

  static create(state: string, expressionId: string | null): WasmFigureHandle {
    const exports = mod.require();
    const stateCode = FIGURE_STATE_IDS[state] ?? 3;
    const exprCode = expressionId !== null ? (FIGURE_EXPRESSION_IDS[expressionId] ?? -1) : -1;
    const ptr = exports.figure_new(stateCode, exprCode);
    if (ptr === 0) {
      throw new Error(`inkling_mascot_wasm failed to allocate FigureEngine for state=${state}`);
    }
    return new WasmFigureHandle(ptr);
  }

  setState(state: string, now: number) {
    if (this.ptr === 0) throw new Error("WasmFigureHandle has been disposed");
    mod.require().figure_set_state(this.ptr, FIGURE_STATE_IDS[state] ?? 3, now);
  }

  setExpression(expressionId: string | null, now: number) {
    if (this.ptr === 0) throw new Error("WasmFigureHandle has been disposed");
    const exprCode = expressionId !== null ? (FIGURE_EXPRESSION_IDS[expressionId] ?? -1) : -1;
    mod.require().figure_set_expression(this.ptr, exprCode, now);
  }

  setLook(
    look: { yaw: number; pitch: number; mix: number; wander: number } | null,
    now: number,
  ) {
    if (this.ptr === 0) throw new Error("WasmFigureHandle has been disposed");
    const exports = mod.require();
    if (look) {
      exports.figure_set_look(this.ptr, 1, look.yaw, look.pitch, look.mix, look.wander, now);
    } else {
      exports.figure_set_look(this.ptr, 0, 0, 0, 0, 1, now);
    }
  }

  sample(now: number): WasmFigureFrame {
    if (this.ptr === 0) throw new Error("WasmFigureHandle has been disposed");
    const exports = mod.require();
    const outPtr = ensureOutBuffer(exports);
    const written = exports.figure_sample(this.ptr, now, outPtr, FIGURE_FRAME_FLOATS);
    if (written !== FIGURE_FRAME_FLOATS) {
      throw new Error(
        `inkling_mascot_wasm wrote ${written} floats, expected ${FIGURE_FRAME_FLOATS}`,
      );
    }

    const view = new Float64Array(exports.memory.buffer, outPtr, FIGURE_FRAME_FLOATS);
    const body = new Float64Array(FIGURE_SAMPLES * 2);
    body.set(view.subarray(0, FIGURE_SAMPLES * 2));

    const eyeBase = FIGURE_SAMPLES * 2;
    const eyeCount = Math.min(2, Math.max(0, Math.round(view[eyeBase]!)));
    const eyes: WasmFigureFrame["eyes"] = [];
    for (let i = 0; i < eyeCount; i++) {
      const s = eyeBase + 1 + i * 13;
      eyes.push({
        m: [view[s]!, view[s + 1]!, view[s + 2]!, view[s + 3]!, view[s + 4]!, view[s + 5]!],
        w: view[s + 6]!,
        h: view[s + 7]!,
        alpha: view[s + 8]!,
        bounds: {
          left: view[s + 9]!,
          top: view[s + 10]!,
          right: view[s + 11]!,
          bottom: view[s + 12]!,
        },
      });
    }

    const discBase = eyeBase + 1 + 2 * 13;
    const notif =
      view[discBase]! > 0.5
        ? { x: view[discBase + 1]!, y: view[discBase + 2]!, r: view[discBase + 3]! }
        : null;
    const notch =
      view[discBase + 4]! > 0.5
        ? { x: view[discBase + 5]!, y: view[discBase + 6]!, r: view[discBase + 7]! }
        : null;

    return { body, eyes, notif, notch };
  }

  dispose() {
    if (this.ptr === 0) return;
    registry?.unregister(this);
    if (mod.ready()) mod.require().figure_free(this.ptr);
    this.ptr = 0;
  }
}
