/**
 * The mascot's fixed measurements: its body, its eyes, its faces and how it
 * stays alive at rest. Everything here is data or a pure function of time.
 *
 * The eye model, the rest gaze, the blink calendar and the faces come from
 * bloub by Jérémy Perret (MIT, see LICENSE.md), which fitted them to a
 * reference video. inkling keeps those numbers and drops the rest of bloub:
 * its other animations, shapes and decor were never shown in the app.
 */

export const TAU = Math.PI * 2;

/** The resting body's radius, in the units every frame is given in. */
export const R = 100;

/** Half the side of the square every canvas maps onto the figure. */
export const VIEW_HALF = 158;

/** Points around the outline; every body is one radius per angle. */
export const SAMPLES = 64;

export const clamp = (v: number, lo = 0, hi = 1) => (v < lo ? lo : v > hi ? hi : v);
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
/** Every morph eases out on this curve, with no overshoot. */
export const easeOut = (t: number) => 1 - (1 - t) ** 5;

/** Smooth noise that repeats every `period` seconds. */
function loopNoise(t: number, period: number, seed: number): number {
  const p = (t / period) * TAU;
  return (
    0.55 * Math.sin(p + seed) +
    0.3 * Math.sin(2 * p + seed * 1.7 + 1.1) +
    0.15 * Math.sin(3 * p + seed * 2.3 + 2.4)
  );
}

export const COS = Float64Array.from({ length: SAMPLES }, (_, i) => Math.cos((i / SAMPLES) * TAU));
export const SIN = Float64Array.from({ length: SAMPLES }, (_, i) => Math.sin((i / SAMPLES) * TAU));

/** The ink-blot body at rest: five lobes over two, its peak at 1.06 so it weighs as much as a circle. */
export const SPLASH: readonly number[] = (() => {
  const raw = Array.from({ length: SAMPLES }, (_, i) => {
    const a = (i / SAMPLES) * TAU;
    return 1 + 0.09 * Math.cos(5 * a + 0.8) + 0.05 * Math.cos(2 * a + 2.0);
  });
  const k = 1.06 / Math.max(...raw);
  return raw.map((r) => r * k);
})();

/** The body's radius at `angle`, between the two nearest samples. */
export function radiusAt(radii: ArrayLike<number>, angle: number): number {
  const n = radii.length;
  const t = ((((angle / TAU) % 1) + 1) % 1) * n;
  const i = Math.floor(t);
  return lerp(radii[i % n]!, radii[(i + 1) % n]!, t - i);
}

/** Head orientation in degrees: yaw right, pitch up, roll a tilt. */
export interface Gaze {
  yaw: number;
  pitch: number;
  roll: number;
}

/** One eye, in body radii: a capsule `w` wide and `h` tall, `open` 1 to 0, tilted `tilt` degrees. */
export interface EyeShape {
  w: number;
  h: number;
  open: number;
  tilt: number;
}

export const REST_GAZE: Gaze = { yaw: 28.49, pitch: 28.62, roll: -13 };
/** Half the angle between the eyes on the head's sphere, in degrees. */
export const EYE_SPLIT = 15.46;
export const EYE_W = 0.223;
export const EYE_H = 0.494;

const eye = (w: number, h: number, tilt = 0, open = 1): EyeShape => ({ w, h, tilt, open });
/** Two matching eyes; a tilt mirrors, so the tops lean together or apart. */
export const pair = (w: number, h: number, tilt = 0, open = 1): [EyeShape, EyeShape] => [
  eye(w, h, tilt, open),
  eye(w, h, -tilt, open),
];

export type ExpressionId =
  | "neutre"
  | "attentif"
  | "surpris"
  | "excite"
  | "heureux"
  | "hilare"
  | "colere"
  | "triste"
  | "effraye"
  | "mefiant"
  | "confus"
  | "curieux"
  | "fier"
  | "timide"
  | "blase"
  | "somnolent";

/** A face: where the head points, how far apart the eyes sit, and their shapes. */
export interface Expression {
  id: ExpressionId;
  gaze: Gaze;
  split: number;
  eyes: [EyeShape, EyeShape];
}

export const EXPRESSIONS: readonly Expression[] = [
  { id: "neutre", gaze: { ...REST_GAZE }, split: EYE_SPLIT, eyes: [eye(EYE_W, EYE_H), eye(EYE_W, EYE_H)] },
  { id: "attentif", gaze: { yaw: 4, pitch: 5, roll: -4 }, split: 16, eyes: pair(0.21, 0.44) },
  { id: "surpris", gaze: { yaw: 3, pitch: -3, roll: 0 }, split: 19, eyes: pair(0.45, 0.47) },
  { id: "excite", gaze: { yaw: 6, pitch: -14, roll: 0 }, split: 19.5, eyes: pair(0.4, 0.56, -10) },
  { id: "heureux", gaze: { yaw: 5, pitch: 9, roll: 0 }, split: 17, eyes: pair(0.27, 0.17, 14) },
  { id: "hilare", gaze: { yaw: 4, pitch: 14, roll: 0 }, split: 18, eyes: pair(0.34, 0.13, 20) },
  { id: "colere", gaze: { yaw: 3, pitch: 7, roll: 0 }, split: 17, eyes: pair(0.34, 0.15, 30) },
  { id: "triste", gaze: { yaw: 3, pitch: -13, roll: 0 }, split: 16, eyes: pair(0.22, 0.4, -28) },
  { id: "effraye", gaze: { yaw: 2, pitch: -20, roll: 0 }, split: 20.5, eyes: pair(0.4, 0.6) },
  {
    id: "mefiant",
    gaze: { yaw: 12, pitch: 6, roll: -6 },
    split: 16,
    eyes: [eye(0.21, 0.4), eye(0.22, 0.15)],
  },
  {
    id: "confus",
    gaze: { yaw: -14, pitch: 3, roll: 8 },
    split: 16.5,
    eyes: [eye(0.2, 0.44, -18), eye(0.28, 0.17, 14)],
  },
  {
    id: "curieux",
    gaze: { yaw: 16, pitch: -9, roll: -15 },
    split: 16.5,
    eyes: [eye(0.24, 0.46, -8), eye(0.2, 0.38, -8)],
  },
  { id: "fier", gaze: { yaw: 5, pitch: 17, roll: 0 }, split: 17, eyes: pair(0.3, 0.15, 18) },
  { id: "timide", gaze: { yaw: -19, pitch: -14, roll: -7 }, split: 14, eyes: pair(0.17, 0.3) },
  { id: "blase", gaze: { yaw: -22, pitch: 2, roll: 0 }, split: 16, eyes: pair(0.3, 0.12) },
  // Half-closed lids go through `open`, the same squash as a blink.
  {
    id: "somnolent",
    gaze: { yaw: 6, pitch: -9, roll: -3 },
    split: 16,
    eyes: pair(0.2, 0.42, 0, 0.42),
  },
];

export const EXPRESSION_BY_ID = new Map<string, Expression>(EXPRESSIONS.map((e) => [e.id, e]));

const lerpEye = (a: EyeShape, b: EyeShape, t: number): EyeShape => ({
  w: lerp(a.w, b.w, t),
  h: lerp(a.h, b.h, t),
  open: lerp(a.open, b.open, t),
  tilt: lerp(a.tilt, b.tilt, t),
});

export const lerpEyes = (a: [EyeShape, EyeShape], b: [EyeShape, EyeShape], t: number) =>
  [lerpEye(a[0], b[0], t), lerpEye(a[1], b[1], t)] as [EyeShape, EyeShape];

export const lerpGaze = (a: Gaze, b: Gaze, t: number): Gaze => ({
  yaw: lerp(a.yaw, b.yaw, t),
  pitch: lerp(a.pitch, b.pitch, t),
  roll: lerp(a.roll, b.roll, t),
});

/** A face part way from `a` to `b`; it keeps `b`'s id, which picks its eye offset. */
export const blendExpression = (a: Expression, b: Expression, t: number): Expression => ({
  id: b.id,
  gaze: lerpGaze(a.gaze, b.gaze, t),
  split: lerp(a.split, b.split, t),
  eyes: lerpEyes(a.eyes, b.eyes, t),
});

/** The same blinks every run, drawn once from a fixed seed: 1.9 to 4.6 s apart, sometimes doubled. */
const BLINKS: Float64Array = (() => {
  let seed = 0x5eed >>> 0;
  const random = () => {
    seed = (seed + 0x6d2b79f5) >>> 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  const out: number[] = [];
  let t = 1.4;
  // The calendar stops at 900 s, as bloub's did; a clock that has run that long blinks no more.
  while (t < 900) {
    out.push(t);
    t += 1.9 + random() * 2.7;
    if (random() < 0.18) {
      out.push(t);
      t += 0.24;
    }
  }
  return Float64Array.from(out);
})();

const BLINK_SECONDS = 0.18;

/** How open the lids are at `t` on the blink calendar: 1 open, 0 shut. */
export function lidAt(t: number): number {
  // The last blink to start by `t`; blinks never overlap, so no other can cover it.
  let lo = 0;
  let hi = BLINKS.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (BLINKS[mid]! <= t) lo = mid + 1;
    else hi = mid;
  }
  if (lo === 0) return 1;
  const k = (t - BLINKS[lo - 1]!) / BLINK_SECONDS;
  if (k > 1) return 1;
  // Shuts fast, opens a little slower.
  return k < 0.45 ? 1 - k / 0.45 : (k - 0.45) / 0.55;
}

/** How tall an eye is drawn at a lid of `lid`: a blink squashes it on screen, never to nothing. */
export const blinkScale = (lid: number) => 0.06 + 0.94 * clamp(lid);

/** Life at rest, as offsets: the gaze wanders, the body floats a hair and breathes. */
export function restLife(t: number, wander: number) {
  return {
    dYaw: (loopNoise(t, 11.3, 0.4) * 5.5 + loopNoise(t, 3.7, 2.1) * 1.6) * wander,
    dPitch: (loopNoise(t, 9.1, 1.3) * 4.2 + loopNoise(t, 4.3, 0.7) * 1.3) * wander,
    dRoll: loopNoise(t, 13.7, 3.2) * 2.2 * wander,
    driftX: loopNoise(t, 7.9, 1.9) * 0.006,
    driftY: loopNoise(t, 5.3, 0.3) * 0.007,
    breath: 1 + Math.sin((t / 3.4) * Math.PI * 2) * 0.005,
  };
}

/** One eye's place on the head: its centre, its tangent frame (SVG a b c d) and how much it faces us. */
interface EyePlace {
  x: number;
  y: number;
  a: number;
  b: number;
  c: number;
  d: number;
  depth: number;
}

type Vec3 = [number, number, number];

const rad = (d: number) => (d * Math.PI) / 180;

function spin(u: Vec3, v: Vec3, angle: number): [Vec3, Vec3] {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  return [
    [u[0] * c + v[0] * s, u[1] * c + v[1] * s, u[2] * c + v[2] * s],
    [v[0] * c - u[0] * s, v[1] * c - u[1] * s, v[2] * c - u[2] * s],
  ];
}

/**
 * The eyes are painted on a sphere: the head turns, and each eye takes the
 * sphere's tangent frame where it sits, seen straight on. The eye nearer the
 * edge comes out narrower and tilted, which is what gives the face volume.
 * Screen axes: x right, y down, z toward the viewer. Inner eye first.
 */
export function eyePlaces(gaze: Gaze, scale: number, split: number): [EyePlace, EyePlace] {
  let f: Vec3 = [0, 0, 1];
  let right: Vec3 = [1, 0, 0];
  let down: Vec3 = [0, 1, 0];
  [f, right] = spin(f, right, rad(gaze.yaw));
  [down, f] = spin(down, f, rad(gaze.pitch));
  [right, down] = spin(right, down, rad(gaze.roll));
  const place = (side: number): EyePlace => {
    const [ef, er] = spin(f, right, rad(split * side));
    return {
      x: ef[0] * scale,
      y: ef[1] * scale,
      a: er[0],
      b: er[1],
      c: down[0],
      d: down[1],
      depth: ef[2],
    };
  };
  return [place(-1), place(1)];
}
