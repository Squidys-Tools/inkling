import { WasmFigureHandle } from "inkling-wasm/mascot";
import type { Expression } from "./model";
import type { StateId } from "./states";

/** A circle, in figure units. */
interface Disc {
  x: number;
  y: number;
  r: number;
}

/** One eye as drawn: a `w` by `h` capsule mapped by `m` (a b c d e f, as canvas and SVG take it). */
export interface FrameEye {
  m: [number, number, number, number, number, number];
  w: number;
  h: number;
  /** Below 1 as the eye turns away toward the head's edge. */
  alpha: number;
  /** Its box before the blink squash, so a crop fitted to it holds still through blinks. */
  bounds: { left: number; top: number; right: number; bottom: number };
}

/** One instant of the figure, in figure units: the square ±VIEW_HALF, the resting body radius R. */
export interface Frame {
  /** The outline: SAMPLES points, x then y, joined by a smooth closed curve. */
  body: Float64Array;
  eyes: FrameEye[];
  notif: Disc | null;
  /** The hole cut in the body around the dot. */
  notch: Disc | null;
}

/**
 * Where the head looks when something outside drives it. `yaw` and `pitch` are
 * absolute and replace the pose's as `mix` rises; `wander` scales the gaze's
 * own drift, so a held look can still feel alive.
 */
export interface Look {
  yaw: number;
  pitch: number;
  mix: number;
  wander: number;
}

/** A face changes over this long. */
export const FACE_MORPH = 0.45;

/**
 * The mascot's motion as a pure function of time: `sample(t)` gives the same
 * frame for the same `t`, so pausing, slowing or seeking never jumps. Changes
 * come in only through the setters, each dated, and morph from that date.
 *
 * Strictly backed by `inkling_mascot_wasm.wasm` with zero JavaScript fallback.
 */
export class FigureEngine {
  private readonly wasm: WasmFigureHandle;
  private cur: StateId;
  private expr: Expression | null;

  constructor(state: StateId, expression: Expression | null) {
    this.cur = state;
    this.expr = expression;
    this.wasm = WasmFigureHandle.create(state, expression?.id ?? null);
  }

  get state(): StateId {
    return this.cur;
  }

  setExpression(expression: Expression | null, now: number) {
    if (expression === this.expr) return;
    this.expr = expression;
    this.wasm.setExpression(expression?.id ?? null, now);
  }

  /**
   * `null` returns to the state's own gaze. It morphs from the look on screen,
   * not the last target, because it runs on every pointer move.
   */
  setLook(look: Look | null, now: number) {
    // A NaN kept once would poison every later frame.
    if (look && !Number.isFinite(look.yaw + look.pitch + look.mix + look.wander)) return;
    this.wasm.setLook(look, now);
  }

  setState(id: StateId, now: number) {
    if (id === this.cur) return;
    this.cur = id;
    this.wasm.setState(id, now);
  }

  sample(now: number): Frame {
    return this.wasm.sample(now);
  }

  dispose() {
    this.wasm.dispose();
  }
}
