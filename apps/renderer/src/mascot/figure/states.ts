import type { InkBlob } from "./field";
import {
  EYE_H,
  EYE_SPLIT,
  EYE_W,
  REST_GAZE,
  SAMPLES,
  TAU,
  clamp,
  pair,
  type EyeShape,
  type Gaze,
} from "./model";

/** The body's outline as one radius per angle, then turned, moved and squashed on screen. */
export interface Body {
  radii: ArrayLike<number>;
  /** radians */
  rot: number;
  /** centre, in body radii */
  cx: number;
  cy: number;
  sx: number;
  sy: number;
}

/** Everything a state sets at one instant, before the face's offset and life at rest. */
export interface Pose {
  body: Body;
  gaze: Gaze;
  split: number;
  eyes: [EyeShape, EyeShape];
  /** The notification dot, in body radii, and the notch it cuts around itself. */
  notif: { x: number; y: number; r: number; notch: number } | null;
  /** When present, the body is traced as the field's union of its ring and these blobs. */
  ink: { blobs: readonly InkBlob[]; neck: number } | null;
}

/** The body radius in figure units; the field's blobs are authored against it. */
const R = 100;

/** A piecewise track, eased into each key like the mouth of an ink bubble. */
function track(keys: readonly [number, number][]) {
  return (t: number) => {
    if (t <= keys[0]![0]) return keys[0]![1];
    for (let i = 1; i < keys.length; i++) {
      const to = keys[i]!;
      if (t > to[0]) continue;
      const from = keys[i - 1]!;
      const span = to[0] - from[0];
      const k = span <= 0 ? 1 : (t - from[0]) / span;
      const eased = k * k * (3 - 2 * k);
      return from[1] + (to[1] - from[1]) * eased;
    }
    return keys[keys.length - 1]![1];
  };
}

/**
 * EXTREME — the blot bursts into droplets strung to the body, then pulls them
 * back and closes. New work, with no shipped behaviour: no mood wears it.
 */
function explosion(t: number): Pose {
  const p = clamp(t / 2.4);
  // Out by 0.42, back by 0.78, then still.
  const out = p < 0.12 ? 0 : p < 0.42 ? (p - 0.12) / 0.3 : p < 0.78 ? 1 - (p - 0.42) / 0.36 : 0;
  const throwOut = out * out * (3 - 2 * out);
  const blobs: InkBlob[] = [];
  for (let i = 0; i < 9; i++) {
    const angle = (i / 9) * TAU + 0.4 + 0.12 * throwOut;
    // At rest the droplets sit inside the rim, so the blot starts whole.
    const distance = R * (0.85 + 0.6 * throwOut);
    const cos = Math.cos(angle);
    const sin = Math.sin(angle);
    blobs.push({ x: cos * distance, y: sin * distance, r: R * (0.13 - 0.02 * throwOut) });
    // A thread between the body and each droplet that thins as it flies, so the
    // burst reads as ink pulled out of the blot and snapping off, not as beads.
    blobs.push({
      x: cos * distance * 0.8,
      y: sin * distance * 0.8,
      r: R * (0.1 - 0.08 * throwOut),
    });
  }
  const core = 1 - 0.3 * Math.sin(Math.PI * clamp((p - 0.05) / 0.85));
  return pose({
    body: { radii: ONES.map((r) => r * core), sx: 1, sy: 1 },
    gaze: { yaw: 4, pitch: 6, roll: 0 },
    split: 18.5,
    eyes: pair(0.34, 0.42),
    ink: { blobs, neck: 0.07 * R },
  });
}

/**
 * EXTREME — the blot sags, drips off its rim into a puddle and pulls itself up.
 * New work, with no shipped behaviour: no mood wears it.
 */
const droopAt = track([
  [0, 0],
  [1.2, 0.16],
  [3.2, 0.9],
  [4.8, 0.9],
  [6.2, 0.1],
  [7, 0],
]);
const dripAt = track([
  [0, 0],
  [1.6, 0],
  [3.4, 0.85],
  [4.9, 0.85],
  [6.2, 0.1],
  [7, 0],
]);

function droop(t: number): Pose {
  const sag = droopAt(t);
  const drip = dripAt(t);
  const swell = Math.min(1, 0.5 * sag + drip);
  const blobs: InkBlob[] = [];
  const radius = (0.24 + 0.14 * swell) * R;
  const depth = (0.86 + 0.12 * swell) * R;
  for (let k = -2; k <= 2; k++) {
    const spread = k / 2;
    blobs.push({
      x: spread * radius * 1.5,
      y: depth - Math.abs(spread) * radius * 0.35,
      r: radius * (1 - Math.abs(spread) * 0.3),
    });
  }
  // Three strands hang out of the body and end in a bulb, so the sag reads as
  // ink pulling down rather than as a wider circle.
  for (let k = 0; k < 3; k++) {
    const angle = 1.25 + k * 0.62;
    const along = 1.1 + 0.04 * Math.sin(t * 0.6 + k);
    const cos = Math.cos(angle);
    const sin = Math.sin(angle);
    const pull = swell * 0.15 * R;
    blobs.push({ x: cos * along * R, y: sin * along * R, r: 0.09 * R });
    blobs.push({
      x: cos * (along * R + pull) + 0.4 * Math.sin(t + k),
      y: sin * (along * R + pull),
      r: (0.12 + 0.04 * swell) * R,
    });
  }
  return pose({
    body: { radii: ONES.map((r) => r * (1 + 0.06 * sag)), sx: 1 + 0.1 * sag, sy: 1 - 0.12 * sag },
    gaze: { yaw: 3, pitch: -13, roll: 0 },
    split: 16,
    eyes: pair(0.22, 0.4, -28),
    ink: { blobs, neck: 0.09 * R },
  });
}

export type StateId =
  | "idle"
  | "notify"
  | "inkling-sway"
  | "inkling-drift"
  | "inkling-drift-faced"
  | "inkling-explosion"
  | "inkling-droop";

export interface StateDef {
  id: StateId;
  /** Seconds to morph in from the state before. */
  morph: number;
  /** A blink hides the change into this state. */
  blinkIn: boolean;
  /** The body is the splash at rest, so the state only moves it. */
  restBody: boolean;
  /** The face is the chosen expression; otherwise the state's own face shows. */
  takesFace: boolean;
  /** The face holds still on the head while the body moves under it. */
  steadyFace: boolean;
  pose(t: number): Pose;
}

const ONES: readonly number[] = new Array<number>(SAMPLES).fill(1);

function pose(over: Partial<Omit<Pose, "body">> & { body?: Partial<Body> } = {}): Pose {
  return {
    gaze: { ...REST_GAZE },
    split: EYE_SPLIT,
    eyes: pair(EYE_W, EYE_H),
    notif: null,
    ink: null,
    ...over,
    body: { radii: ONES, rot: 0, cx: 0, cy: 0, sx: 1, sy: 1, ...over.body },
  };
}

/** Where the notification dot sits: up and right, just on the outline, popping 14 % as it lands. */
const NOTIF_ANGLE = -42;
const NOTIF_DIST = 1.003;
const NOTIF_R = 0.15;
const NOTIF_POP = 1.14;
/** The gap the notch leaves between the dot and the body. */
const NOTIF_MARGIN = 0.054;

/**
 * Ink stirring: four lobes that fade, return and travel at their own rates, some
 * one way and some the other. The body never turns as a whole, so it ripples like
 * ink rather than spinning like a wheel. The peak stays at 1.06, so it changes
 * shape, never size. Its face sits tighter and more central than the rest face.
 */
function drift(t: number): Pose {
  const wave = (base: number, depth: number, period: number, phase: number) =>
    base + depth * Math.sin((t * TAU) / period + phase);
  const a5 = wave(0.033, 0.019, 14, 0);
  const a3 = wave(0.024, 0.013, 10, 2.1);
  const a2 = wave(0.018, 0.0096, 21, 4.2);
  const a7 = wave(0.0072, 0.0036, 6, 1.3);
  const p5 = 0.8 + (t * TAU) / 26;
  const p3 = 2.0 - (t * TAU) / 17;
  const p2 = 2.0;
  const p7 = (t * TAU) / 8;
  const raw = Array.from({ length: SAMPLES }, (_, i) => {
    const a = (i / SAMPLES) * TAU;
    return (
      1 +
      a5 * Math.cos(5 * a + p5) +
      a3 * Math.cos(3 * a + p3) +
      a2 * Math.cos(2 * a + p2) +
      a7 * Math.cos(7 * a + p7)
    );
  });
  const peak = Math.max(...raw);
  return pose({
    body: { radii: raw.map((r) => (r * 1.06) / peak) },
    gaze: { ...REST_GAZE, yaw: 15 },
    split: 10.5,
  });
}

const STATES: readonly StateDef[] = [
  {
    // At rest, and the one state that shows a sad face in the sidebar.
    id: "idle",
    morph: 0.45,
    blinkIn: false,
    restBody: true,
    takesFace: true,
    steadyFace: false,
    pose: () => pose(),
  },
  {
    // Jobs are running: the dot pops in up and right, and the eyes look away from it.
    id: "notify",
    morph: 0.5,
    blinkIn: true,
    restBody: true,
    takesFace: false,
    steadyFace: false,
    pose: (t) => {
      const p = clamp(t / 0.45);
      const pop = 1 + (NOTIF_POP - 1) * Math.sin(p * Math.PI) * (1 - p * 0.35);
      const r = NOTIF_R * (p < 1 ? pop : 1);
      const a = (NOTIF_ANGLE * Math.PI) / 180;
      return pose({
        gaze: { yaw: -21.94, pitch: -5.82, roll: -12.2 },
        split: 18.89,
        eyes: pair(0.505, 0.498),
        notif: {
          x: Math.cos(a) * NOTIF_DIST,
          y: Math.sin(a) * NOTIF_DIST,
          r,
          notch: r + NOTIF_MARGIN,
        },
      });
    },
  },
  {
    // Reduced motion's rest: a slow ±6° rock and a 1.5 % breath.
    id: "inkling-sway",
    morph: 0.6,
    blinkIn: false,
    restBody: true,
    takesFace: true,
    steadyFace: false,
    pose: (t) =>
      pose({
        body: { rot: 0.1 * Math.sin((t * TAU) / 6), sy: 1 + 0.015 * Math.sin((t * TAU) / 3) },
      }),
  },
  {
    // The sidebar: drift with its own steady face, which no expression replaces.
    id: "inkling-drift",
    morph: 0.8,
    blinkIn: false,
    restBody: false,
    takesFace: false,
    steadyFace: true,
    pose: drift,
  },
  {
    // The same drift taking an expression, for the welcome screens and the README.
    id: "inkling-drift-faced",
    morph: 0.8,
    blinkIn: false,
    restBody: false,
    takesFace: true,
    steadyFace: true,
    pose: drift,
  },
  {
    // The burst: new work, kept out of every mood until something asks for it.
    id: "inkling-explosion",
    morph: 0.3,
    blinkIn: false,
    restBody: false,
    takesFace: false,
    steadyFace: true,
    pose: explosion,
  },
  {
    // The sag: new work, kept out of every mood until something asks for it.
    id: "inkling-droop",
    morph: 0.9,
    blinkIn: false,
    restBody: false,
    takesFace: false,
    steadyFace: true,
    pose: droop,
  },
];

export const STATE_BY_ID = new Map<StateId, StateDef>(STATES.map((s) => [s.id, s]));
