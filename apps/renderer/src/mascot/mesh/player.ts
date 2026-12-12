/**
 * The prototype's player: one clock, one shared frame loop, and a paint budget
 * per surface. It repaints only when the frame budget allows and the figure
 * actually moved, and it stops entirely at rest, on a hidden page and under
 * reduced motion, where it paints its final pose once.
 */
import { liveliness } from "../bot/face";
import { LOOK_MORPH, NO_LOOK, lerpLook, type Look } from "../bot/look";
import { ANIMS, FACES, type ExpressionId } from "./data";
import { buildFrame, type Frame } from "./geometry";
import { concreteFace, lerpBody, lerpFace, readBody, type Face } from "./rig";
import type { MotionEnvironment } from "../motion.ts";

export interface MeshPose {
  anim: string;
  face: ExpressionId;
}

const WAKE_MS = 4000;
const MAX_STEP = 0.064;
const easeOutQuint = (t: number) => 1 - (1 - t) ** 5;
const clamp01 = (v: number) => (v < 0 ? 0 : v > 1 ? 1 : v);

type Gate = "body" | "eyes";

type Painter = {
  paint: (frame: Frame) => void;
  visible: boolean;
  live: boolean;
  /** Paints per second this canvas needs; a small figure drawing only its eyes needs fewer. */
  fps: number;
  /** Which movement the paint gate watches. */
  gate: Gate;
  /** Below this much movement (viewBox units) the paint is skipped. */
  minMove: number;
  lastPaint: number;
  /** The eye poses at the last paint, so a slow canvas measures what it has not drawn. */
  mark: Float32Array;
};

const NO_FACE: Face = concreteFace(FACES.neutre);

export class MeshPlayer {
  private readonly env: MotionEnvironment;
  private pose: MeshPose;
  private prevPose: MeshPose | null = null;
  private prevAt = 0;
  private at = 0;
  private clock = 0;
  private speed: number;
  private fps: number;
  private frame: Frame;
  private painters = new Set<Painter>();
  private handle = 0;
  private running = false;
  private last = 0;
  private awakeMs = 0;
  private look: Look = NO_LOOK;
  private lookPrev: Look = NO_LOOK;
  private lookAt = 0;
  private faceTime = 0;
  private faceFrom = NO_FACE;
  private stopListening: (() => void) | null = null;
  private readonly alive: boolean;

  constructor(
    env: MotionEnvironment,
    pose: MeshPose,
    {
      speed = 1,
      fps = 30,
      look,
      alive = false,
    }: { speed?: number; fps?: number; look?: Look; alive?: boolean } = {},
  ) {
    this.env = env;
    this.pose = pose;
    this.speed = speed;
    this.fps = fps;
    this.alive = alive;
    if (look) this.look = look;
    this.lookPrev = this.look;
    this.frame = this.sample(0);
  }

  private faceFor(pose: MeshPose): Face {
    const anim = ANIMS[pose.anim] ?? ANIMS.drift!;
    if (anim.baseFace) return concreteFace(FACES[pose.face] ?? FACES.neutre);
    if (anim.face) return concreteFace(anim.face);
    return NO_FACE;
  }

  /** Blends the body and face of the outgoing state on the same ease as its morph. */
  private target(now: number) {
    const anim = ANIMS[this.pose.anim] ?? ANIMS.drift!;
    const local = Math.max(0, now - this.at);
    let body = readBody(anim.body, local);
    let face = this.faceFor(this.pose);
    if (this.faceTime > 0) {
      const k = clamp01((now - this.faceTime) / 0.45);
      if (k < 1) face = lerpFace(this.faceFrom, face, easeOutQuint(k));
    }
    if (this.prevPose) {
      const prevAnim = ANIMS[this.prevPose.anim] ?? ANIMS.drift!;
      const since = now - this.at;
      if (since < anim.morph) {
        const k = easeOutQuint(clamp01(since / anim.morph));
        const prevLocal = Math.max(0, now - this.prevAt);
        body = lerpBody(readBody(prevAnim.body, prevLocal), body, k);
        face = lerpFace(this.faceFor(this.prevPose), face, k);
      } else {
        this.prevPose = null;
      }
    }
    return { anim, body, face };
  }

  sample(now: number): Frame {
    const { anim, body, face } = this.target(now);
    const look = this.lookAtTime(now);
    const alive = true;
    const life = liveliness(now, { wander: look.wander, blink: alive });
    const gaze = {
      yaw: face.gaze.yaw + (look.yaw - face.gaze.yaw) * look.mix + life.dYaw,
      pitch: face.gaze.pitch + (look.pitch - face.gaze.pitch) * look.mix + life.dPitch,
      roll: face.gaze.roll + life.dRoll,
    };
    const posture = { ...body, sy: body.sy * life.breath };
    const faceId = anim.baseFace ? this.pose.face : "none";
    return buildFrame(
      anim,
      posture,
      face,
      faceId,
      gaze,
      life.lid,
      { x: life.driftX, y: life.driftY },
      Math.max(0, now - this.at),
    );
  }

  private lookAtTime(now: number): Look {
    const k = (now - this.lookAt) / LOOK_MORPH;
    if (k >= 1) return this.look;
    return lerpLook(this.lookPrev, this.look, easeOutQuint(clamp01(k)));
  }

  get current(): Frame {
    return this.frame;
  }

  get state(): string {
    return this.pose.anim;
  }

  attach(
    paint: (frame: Frame) => void,
    {
      live = false,
      fps = this.fps,
      gate = "body" as Gate,
      minMove = 0.4,
    }: { live?: boolean; fps?: number; gate?: Gate; minMove?: number } = {},
  ) {
    const painter: Painter = {
      paint,
      visible: false,
      live,
      fps,
      gate,
      minMove,
      lastPaint: 0,
      mark: new Float32Array(10).fill(Number.NaN),
    };
    this.painters.add(painter);
    this.stopListening ??= this.env.subscribe(() => this.refresh());
    return {
      setVisible: (visible: boolean) => {
        const shown = visible && !painter.visible;
        painter.visible = visible;
        if (visible) paint(this.frame);
        if (shown) this.wake();
        else this.sync();
      },
      detach: () => {
        this.painters.delete(painter);
        this.sync();
        if (this.painters.size > 0) return;
        this.stopListening?.();
        this.stopListening = null;
      },
    };
  }

  wake() {
    this.awakeMs = Math.max(this.awakeMs, WAKE_MS);
    this.sync();
  }

  setPose(pose: MeshPose) {
    if (pose.anim === this.pose.anim && pose.face === this.pose.face) return;
    const faceChanged = pose.face !== this.pose.face;
    const animChanged = pose.anim !== this.pose.anim;
    if (faceChanged) {
      this.faceFrom = this.faceFor(this.pose);
      this.faceTime = this.clock;
    }
    if (animChanged) {
      this.prevPose = this.pose;
      this.prevAt = this.at;
    }
    this.pose = pose;
    this.at = this.clock;
    this.wake();
    this.settle();
  }

  setLook(look: Look | null) {
    this.lookPrev = this.lookAtTime(this.clock);
    this.look = look ?? NO_LOOK;
    this.lookAt = this.clock;
    this.wake();
    this.settle();
  }

  setSpeed(speed: number) {
    this.speed = speed;
  }

  setFps(fps: number) {
    this.fps = fps;
  }

  private refresh() {
    this.sync();
    if (this.running) return;
    this.frame = this.sample(this.clock);
    this.paintVisible();
  }

  private settle() {
    if (this.running) return;
    this.frame = this.sample(this.clock);
    this.paintVisible();
  }

  private sync() {
    const shown = [...this.painters].filter((painter) => painter.visible);
    const wanted =
      !this.env.reducedMotion() &&
      !this.env.hidden() &&
      shown.length > 0 &&
      (this.alive ||
        this.awakeMs > 0 ||
        shown.some((painter) => painter.live) ||
        liveliness(this.clock).lid < 1);
    if (wanted === this.running) return;
    this.running = wanted;
    if (wanted) {
      this.last = 0;
      this.handle = this.env.requestFrame(this.tick);
    } else {
      this.env.cancelFrame(this.handle);
    }
  }

  private readonly tick = (ms: number) => {
    this.handle = this.env.requestFrame(this.tick);
    const elapsed = this.last ? ms - this.last : 0;
    this.last = ms;
    const step = Math.min(elapsed / 1000, MAX_STEP);
    this.clock += step * this.speed;
    const frame = this.sample(this.clock);
    if (this.painters.size > 0) this.frame = frame;
    for (const painter of this.painters) {
      if (!painter.visible) continue;
      if (ms - painter.lastPaint < 1000 / painter.fps - 4) continue;
      const moved = painter.gate === "eyes" ? unmarkedEyes(frame, painter.mark) : frame.moved;
      // Below a fraction of a viewBox unit the eye cannot see the move; skip
      // the paint and let the compositor hold its last frame.
      if (moved <= painter.minMove && painter.lastPaint !== 0) continue;
      painter.lastPaint = ms;
      markEyes(frame, painter.mark);
      painter.paint(frame);
    }
    this.awakeMs = Math.max(0, this.awakeMs - elapsed);
    if (this.awakeMs === 0) this.sync();
  };

  private paintVisible() {
    for (const painter of this.painters) if (painter.visible) painter.paint(this.frame);
  }
}

/** How far the eyes have moved since this canvas last drew them, in viewBox units. */
function unmarkedEyes(frame: Frame, mark: Float32Array) {
  let moved = 0;
  for (let i = 0; i < frame.holeCount; i++) {
    const eye = frame.holes[i]!;
    const at = i * 5;
    if (Number.isNaN(mark[at]!)) return Number.POSITIVE_INFINITY;
    moved +=
      Math.abs(eye.x - mark[at]!) +
      Math.abs(eye.y - mark[at + 1]!) +
      Math.abs(eye.w - mark[at + 2]!) +
      Math.abs(eye.h - mark[at + 3]!) +
      Math.abs(eye.k - mark[at + 4]!) * 40;
  }
  return moved;
}

function markEyes(frame: Frame, mark: Float32Array) {
  mark.fill(Number.NaN);
  for (let i = 0; i < frame.holeCount; i++) {
    const eye = frame.holes[i]!;
    const at = i * 5;
    mark[at] = eye.x;
    mark[at + 1] = eye.y;
    mark[at + 2] = eye.w;
    mark[at + 3] = eye.h;
    mark[at + 4] = eye.k;
  }
}

/** The search field's crop around both eyes, as the shipped `eyesView` computes it. */
export function eyesCrop(frame: Frame) {
  const pad = 6;
  let left = Infinity;
  let right = -Infinity;
  let top = Infinity;
  let bottom = -Infinity;
  for (let i = 0; i < frame.holeCount; i++) {
    const eye = frame.holes[i]!;
    // The capsule's box under its own axes, without the blink, so the crop
    // holds still while the eyes close.
    const r = Math.min(eye.w, eye.h) / 2;
    const rx =
      Math.abs(eye.ax) * (eye.w / 2 - r) +
      Math.abs(eye.cx) * (eye.h / 2 - r) +
      r * Math.hypot(eye.ax, eye.cx);
    const ry =
      Math.abs(eye.ay) * (eye.w / 2 - r) +
      Math.abs(eye.cy) * (eye.h / 2 - r) +
      r * Math.hypot(eye.ay, eye.cy);
    left = Math.min(left, eye.x - rx);
    right = Math.max(right, eye.x + rx);
    top = Math.min(top, eye.y - ry);
    bottom = Math.max(bottom, eye.y + ry);
  }
  if (!Number.isFinite(left)) return { x: -14, y: -88, width: 78, height: 80 };
  const aspect = 80 / 78;
  const width = Math.max(78, right - left + pad * 2, (bottom - top + pad * 2) / aspect);
  const height = width * aspect;
  return {
    x: (left + right - width) / 2,
    y: (top + bottom - height) / 2,
    width,
    height,
  };
}
