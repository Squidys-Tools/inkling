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
}

export type StateId = "idle" | "notify" | "inkling-sway" | "inkling-drift" | "inkling-drift-faced";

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
 * Ink stirring: four lobes that fade, return and travel at their own rates, one
 * turn every 24 s. The peak stays at 1.06, so the body changes shape, never size.
 * Its face sits tighter and more central than the rest face, which a turning
 * body would otherwise walk into a lobe.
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
  const p2 = 2.0 + 0.3 * Math.sin((t * TAU) / 15);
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
    body: { radii: raw.map((r) => (r * 1.06) / peak), rot: (t * TAU) / 24 },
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
];

export const STATE_BY_ID = new Map<StateId, StateDef>(STATES.map((s) => [s.id, s]));
