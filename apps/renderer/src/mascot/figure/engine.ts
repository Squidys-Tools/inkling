import { WasmFigureHandle, initMascotWasm, isMascotWasmReady } from "inkling-wasm/mascot";
import { FACE_OFFSETS } from "./faceOffsets";
import {
  COS,
  R,
  SAMPLES,
  SIN,
  SPLASH,
  blendExpression,
  blinkScale,
  clamp,
  easeOut,
  eyePlaces,
  lerp,
  lerpEyes,
  lerpGaze,
  lidAt,
  radiusAt,
  restLife,
  TAU,
  type Expression,
} from "./model";
import { STATE_BY_ID, type Body, type Pose, type StateDef, type StateId } from "./states";

if (typeof window !== "undefined") void initMascotWasm();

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

const NO_LOOK: Look = { yaw: 0, pitch: 0, mix: 0, wander: 1 };
/** Shorter than a face morph, so a look that follows the pointer feels attentive, not slow. */
const LOOK_MORPH = 0.24;
/** A face changes over this long. */
export const FACE_MORPH = 0.45;
/** Closest an eye may come to the outline on a steady face, in body radii. */
const FACE_MARGIN = 0.11;
const NO_OFFSET = { x: 0, y: 0 };

const lerpLook = (a: Look, b: Look, t: number): Look => ({
  yaw: lerp(a.yaw, b.yaw, t),
  pitch: lerp(a.pitch, b.pitch, t),
  mix: lerp(a.mix, b.mix, t),
  wander: lerp(a.wander, b.wander, t),
});

function blendBody(a: Body, b: Body, t: number): Body {
  const radii = new Float64Array(SAMPLES);
  for (let i = 0; i < SAMPLES; i++) radii[i] = lerp(a.radii[i]!, b.radii[i]!, t);
  // The short way round, so +170° to -170° does not spin a whole turn.
  let dRot = b.rot - a.rot;
  while (dRot > Math.PI) dRot -= TAU;
  while (dRot < -Math.PI) dRot += TAU;
  return {
    radii,
    rot: a.rot + dRot * t,
    cx: lerp(a.cx, b.cx, t),
    cy: lerp(a.cy, b.cy, t),
    sx: lerp(a.sx, b.sx, t),
    sy: lerp(a.sy, b.sy, t),
  };
}

function blendPose(a: Pose, b: Pose, t: number): Pose {
  return {
    body: blendBody(a.body, b.body, t),
    gaze: lerpGaze(a.gaze, b.gaze, t),
    split: lerp(a.split, b.split, t),
    eyes: lerpEyes(a.eyes, b.eyes, t),
    // The dot belongs to one state; it switches halfway rather than blending.
    notif: t < 0.5 ? a.notif : b.notif,
  };
}

/** One eye about to be drawn, in figure units, before it is kept inside the body. */
interface Placed {
  w: number;
  h: number;
  ax: number;
  ay: number;
  cx: number;
  cy: number;
  k: number;
  x: number;
  y: number;
  alpha: number;
}

/**
 * Slides both eyes toward the body's centre until each capsule sits
 * FACE_MARGIN inside the outline. It pushes by the current overlap, which
 * changes smoothly with time, so the face glides clear of a passing lobe.
 */
function keepInside(eyes: Placed[], body: Body, cx: number, cy: number) {
  const squash = Math.min(body.sx, body.sy);
  const edge = (x: number, y: number) =>
    radiusAt(body.radii, Math.atan2(y, x) - body.rot) * squash * R;
  for (let pass = 0; pass < 3; pass++) {
    let pushX = 0;
    let pushY = 0;
    for (const eye of eyes) {
      const hw = eye.w / 2;
      const hh = eye.h / 2;
      const r = Math.min(hw, hh);
      let overflow = 0;
      for (let i = 0; i < 16; i++) {
        const a = (i / 16) * Math.PI * 2;
        const ca = Math.cos(a);
        const sa = Math.sin(a);
        const px = Math.sign(ca) * (hw - r) + r * ca;
        const py = Math.sign(sa) * (hh - r) + r * sa;
        const qx = eye.x + eye.ax * px + eye.cx * py - cx;
        const qy = eye.y + (eye.ay * px + eye.cy * py) * eye.k - cy;
        overflow = Math.max(overflow, Math.hypot(qx, qy) + FACE_MARGIN * R - edge(qx, qy));
      }
      const dx = eye.x - cx;
      const dy = eye.y - cy;
      const len = Math.hypot(dx, dy);
      if (overflow <= 0 || len < 1e-6) continue;
      pushX -= (overflow * dx) / len;
      pushY -= (overflow * dy) / len;
    }
    if (pushX === 0 && pushY === 0) return;
    for (const eye of eyes) {
      eye.x += pushX;
      eye.y += pushY;
    }
  }
}

type PendingOp =
  | { kind: "state"; id: StateId; now: number }
  | { kind: "expr"; id: string | null; now: number }
  | { kind: "look"; look: Look | null; now: number };

/**
 * The mascot's motion as a pure function of time: `sample(t)` gives the same
 * frame for the same `t`, so pausing, slowing or seeking never jumps. Changes
 * come in only through the setters, each dated, and morph from that date.
 *
 * Delegates frame math to `inkling_mascot_wasm.wasm` as soon as the module is
 * ready, with an identical TypeScript fallback for synchronous SSR/first-frame boot.
 */
export class FigureEngine {
  private readonly initialState: StateId;
  private readonly initialExprId: string | null;
  private wasm: WasmFigureHandle | null;
  private pendingOps: PendingOp[] = [];
  private cur: StateId;
  private prev: StateId | null = null;
  /** Set only when a state change lands mid-morph; see `setState`. */
  private frozen: Pose | null = null;
  private tCur = 0;
  private tPrev = 0;
  private blinkAt = -10;
  private expr: Expression | null;
  private exprPrev: Expression | null = null;
  private exprAt = -10;
  private look: Look = NO_LOOK;
  private lookPrev: Look = NO_LOOK;
  private lookAt = -10;

  constructor(state: StateId, expression: Expression | null) {
    this.initialState = state;
    this.initialExprId = expression?.id ?? null;
    this.cur = state;
    this.expr = expression;
    this.wasm = WasmFigureHandle.tryCreate(state, this.initialExprId);
  }

  get state(): StateId {
    return this.cur;
  }

  private ensureWasm(): WasmFigureHandle | null {
    if (this.wasm) return this.wasm;
    if (!isMascotWasmReady()) return null;
    const handle = WasmFigureHandle.tryCreate(this.initialState, this.initialExprId);
    if (!handle) return null;
    for (const op of this.pendingOps) {
      if (op.kind === "state") handle.setState(op.id, op.now);
      else if (op.kind === "expr") handle.setExpression(op.id, op.now);
      else handle.setLook(op.look, op.now);
    }
    this.pendingOps = [];
    this.wasm = handle;
    return handle;
  }

  setExpression(expression: Expression | null, now: number) {
    if (expression === this.expr) return;
    this.exprPrev = this.expr;
    this.expr = expression;
    this.exprAt = now;
    const id = expression?.id ?? null;
    if (this.wasm) this.wasm.setExpression(id, now);
    else this.pendingOps.push({ kind: "expr", id, now });
  }

  /**
   * `null` returns to the state's own gaze. It morphs from the look on screen,
   * not the last target, because it runs on every pointer move.
   */
  setLook(look: Look | null, now: number) {
    // A NaN kept once would poison every later frame.
    if (look && !Number.isFinite(look.yaw + look.pitch + look.mix + look.wander)) return;
    this.lookPrev = this.lookAtTime(now);
    this.look = look ?? NO_LOOK;
    this.lookAt = now;
    if (this.wasm) this.wasm.setLook(look, now);
    else this.pendingOps.push({ kind: "look", look, now });
  }

  /**
   * One state of history is kept, so a change that lands mid-morph freezes the
   * blended pose on screen and morphs from it; morphing from the left state's
   * own pose would jump. Only then, or the left state would stop moving.
   */
  setState(id: StateId, now: number) {
    if (id === this.cur) return;
    const midMorph = this.prev !== null && now - this.tCur < this.def(this.cur).morph;
    this.frozen = midMorph ? this.blendedPose(now, this.exprAtTime(now)) : null;
    this.prev = this.cur;
    this.tPrev = this.tCur;
    this.cur = id;
    this.tCur = now;
    if (this.def(id).blinkIn) this.blinkAt = now;
    if (this.wasm) this.wasm.setState(id, now);
    else this.pendingOps.push({ kind: "state", id, now });
  }

  sample(now: number): Frame {
    const wasm = this.ensureWasm();
    if (wasm) {
      const frame = wasm.sample(now);
      if (frame) return frame;
    }
    return this.sampleJs(now);
  }

  private sampleJs(now: number): Frame {
    const def = this.def(this.cur);
    const expr = this.exprAtTime(now);
    const since = now - this.tCur;
    const morphing = since < def.morph && (this.frozen !== null || this.prev !== null);
    // Clamped: before the change the ease would extrapolate far past its start.
    const ratio = morphing ? easeOut(clamp(since / def.morph)) : 1;
    const pose = this.blendedPose(now, expr);
    let offset = this.faceOffset(now, this.cur);
    if (morphing && this.prev) {
      const before = this.faceOffset(now, this.prev);
      offset = { x: lerp(before.x, offset.x, ratio), y: lerp(before.y, offset.y, ratio) };
    }

    const look = this.lookAtTime(now);
    const life = restLife(now, look.wander);
    // The look replaces the pose's aim, and the wander is added after, so it survives a held look.
    // The roll never follows the look: the head's tilt is the character.
    const gaze = {
      yaw: lerp(pose.gaze.yaw, look.yaw, look.mix) + life.dYaw,
      pitch: lerp(pose.gaze.pitch, look.pitch, look.mix) + life.dPitch,
      roll: pose.gaze.roll + life.dRoll,
    };
    // A blink hides each change into a `blinkIn` state, on top of the calendar.
    const forced = clamp((now - this.blinkAt) / 0.2);
    const lid = Math.min(lidAt(now), forced < 1 ? Math.abs(forced * 2 - 1) : 1);

    const { body: b } = pose;
    const cx = b.cx + life.driftX;
    const cy = b.cy + life.driftY;
    const sy = b.sy * life.breath;
    const cr = Math.cos(b.rot);
    const sr = Math.sin(b.rot);
    const ring = new Float64Array(SAMPLES * 2);
    for (let i = 0; i < SAMPLES; i++) {
      const x = b.radii[i]! * COS[i]!;
      const y = b.radii[i]! * SIN[i]!;
      ring[2 * i] = ((x * cr - y * sr) * b.sx + cx) * R;
      ring[2 * i + 1] = ((x * sr + y * cr) * sy + cy) * R;
    }

    // Eyes and the dot sit on a unit sphere stretched to the body's radius in
    // their direction. A steady face skips that, or passing lobes would pump the eyes apart.
    const reach = (x: number, y: number) =>
      def.steadyFace ? 1 : radiusAt(b.radii, Math.atan2(y, x) - b.rot);

    const placed: Placed[] = [];
    const places = eyePlaces(gaze, R, pose.split);
    for (let i = 0; i < 2; i++) {
      const e = places[i]!;
      if (e.depth <= 0.02) continue;
      const shape = pose.eyes[i]!;
      // The eye's own tilt turns it within the tangent frame; the blink then squashes it on screen.
      const phi = (shape.tilt * Math.PI) / 180;
      const cp = Math.cos(phi);
      const sp = Math.sin(phi);
      const fit = reach(e.x, e.y);
      placed.push({
        w: shape.w * R,
        h: shape.h * R,
        ax: e.a * cp + e.c * sp,
        ay: e.b * cp + e.d * sp,
        cx: -e.a * sp + e.c * cp,
        cy: -e.b * sp + e.d * cp,
        k: blinkScale(Math.min(lid, shape.open)),
        x: e.x * fit + (life.driftX + offset.x) * R,
        y: e.y * fit + (life.driftY + offset.y) * R,
        alpha: clamp(e.depth / 0.12),
      });
    }
    if (def.steadyFace) keepInside(placed, b, (b.cx + life.driftX) * R, (b.cy + life.driftY) * R);

    const eyes = placed.map((p): FrameEye => {
      // A capsule is a rectangle grown by its end radius, so its box is the rectangle's plus the disc's.
      const r = Math.min(p.w, p.h) / 2;
      const rx =
        Math.abs(p.ax) * (p.w / 2 - r) +
        Math.abs(p.cx) * (p.h / 2 - r) +
        r * Math.hypot(p.ax, p.cx);
      const ry =
        Math.abs(p.ay) * (p.w / 2 - r) +
        Math.abs(p.cy) * (p.h / 2 - r) +
        r * Math.hypot(p.ay, p.cy);
      return {
        m: [p.ax, p.ay * p.k, p.cx, p.cy * p.k, p.x, p.y],
        w: p.w,
        h: p.h,
        alpha: p.alpha,
        bounds: { left: p.x - rx, top: p.y - ry, right: p.x + rx, bottom: p.y + ry },
      };
    });

    let notif: Disc | null = null;
    let notch: Disc | null = null;
    if (pose.notif) {
      const fit = reach(pose.notif.x, pose.notif.y);
      const x = (pose.notif.x * fit + life.driftX) * R;
      const y = (pose.notif.y * fit + life.driftY) * R;
      notif = { x, y, r: pose.notif.r * R };
      notch = { x, y, r: pose.notif.notch * R };
    }
    return { body: ring, eyes, notif, notch };
  }

  private def(id: StateId): StateDef {
    return STATE_BY_ID.get(id)!;
  }

  private exprAtTime(now: number): Expression | null {
    const to = this.expr;
    const from = this.exprPrev;
    if (!to || !from) return to;
    const k = (now - this.exprAt) / FACE_MORPH;
    if (k >= 1) return to;
    return blendExpression(from, to, easeOut(clamp(k)));
  }

  private lookAtTime(now: number): Look {
    const k = (now - this.lookAt) / LOOK_MORPH;
    if (k >= 1) return this.look;
    return lerpLook(this.lookPrev, this.look, easeOut(clamp(k)));
  }

  private posed(def: StateDef, t: number, expr: Expression | null): Pose {
    const pose = def.pose(t);
    if (def.restBody) pose.body.radii = SPLASH;
    if (def.takesFace && expr) {
      pose.gaze = expr.gaze;
      pose.split = expr.split;
      pose.eyes = expr.eyes;
    }
    return pose;
  }

  /** The pose at `now` before the face offset and life at rest, morphing from the last state. */
  private blendedPose(now: number, expr: Expression | null): Pose {
    const def = this.def(this.cur);
    const pose = this.posed(def, Math.max(0, now - this.tCur), expr);
    const since = now - this.tCur;
    if (since >= def.morph) return pose;
    const origin =
      this.frozen ??
      (this.prev ? this.posed(this.def(this.prev), Math.max(0, now - this.tPrev), expr) : null);
    if (!origin) return pose;
    return blendPose(origin, pose, easeOut(clamp(since / def.morph)));
  }

  /** The face's offset on the splash for `state`, morphing with the face as it changes. */
  private faceOffset(now: number, state: StateId): { x: number; y: number } {
    const to = offsetFor(state, this.expr);
    const from = offsetFor(state, this.exprPrev);
    if (to === from) return to;
    const k = (now - this.exprAt) / FACE_MORPH;
    if (k >= 1) return to;
    const t = easeOut(clamp(k));
    return { x: lerp(from.x, to.x, t), y: lerp(from.y, to.y, t) };
  }
}

const OFFSETS = new Map(
  Object.entries(FACE_OFFSETS).map(([key, [x, y]]) => [key, { x, y }] as const),
);

function offsetFor(state: StateId, expr: Expression | null) {
  const def = STATE_BY_ID.get(state)!;
  if (!def.restBody) return NO_OFFSET;
  const face = def.takesFace && expr ? expr.id : "";
  return OFFSETS.get(`${state}|${face}`) ?? OFFSETS.get(`${state}|`) ?? NO_OFFSET;
}
