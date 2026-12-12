/**
 * The mascot's animations as data. A state is a set of named channels over time
 * plus, if it needs one, its own face; a face is four numbers' worth of eye
 * placement. Nothing here calls the engine: change a number, reload, see it.
 */
import { REST_GAZE } from "../bot/face.ts";
import type { Face, Ripple, StateData } from "./types.ts";

/**
 * The resting ink blob's outline: four harmonics, each with its own phase
 * drift and breath period. Their periods have no common multiple, so the
 * silhouette never quite repeats — the same trick the hand-written drift used,
 * now four numbers instead of ninety-six samples.
 */
/**
 * The still body every state without its own ripple wears — the same outline as
 * the shipped `inkling-splash` skin, which is `1 + 0.09cos(5a+0.8) + 0.05cos(2a+2)`
 * normalised so its peak sits at 1.06.
 */
export const SPLASH: Ripple[] = [
  { amp: 0.0844, freq: 5, phase: 0.8 },
  { amp: 0.0469, freq: 2, phase: 2.0 },
];

/**
 * The splash skin is normalised to a 1.06 peak, so a state that wears it rests
 * 6.2% inside the rig unit. States that use the default ripple carry this.
 */
const SPLASH_SCALE = 0.938;

const INK_RIPPLE: Ripple[] = [
  { amp: 0.033, freq: 5, phase: 0.8, drift: 1 / 26, period: 14, depth: 0.58 },
  { amp: 0.024, freq: 3, phase: 2.0, drift: -1 / 17, period: 10, depth: 0.54 },
  { amp: 0.018, freq: 2, phase: 2.0, period: 21, depth: 0.53 },
  { amp: 0.0072, freq: 7, phase: 0, drift: 1 / 8, period: 6, depth: 0.5 },
];

/** How the blob settles: a slow turn, a breath, and the lobes' tides. */
const DRIFT_CHANNELS: StateData["channels"] = {
  "body.spin": { wave: [{ amp: 0.2618, period: 24 }] },
  "body.sy": { wave: [{ amp: 0.005, period: 3.4 }] },
};

export const STATES: StateData[] = [
  {
    // The sidebar default. Its own face, tightened so the rotating lobes never
    // crowd the eyes — the face of `neutre`, pulled in and recentred.
    id: "inkling-drift",
    fps: 30,
    duration: 24,
    morph: 0.8,
    face: "own",
    expression: "drift",
    steadyFace: true,
    ripple: INK_RIPPLE,
    channels: DRIFT_CHANNELS,
  },
  {
    // Same body, an expression on top. The welcome screens and the README use it.
    id: "inkling-drift-faced",
    fps: 30,
    duration: 24,
    morph: 0.8,
    face: "inherit",
    steadyFace: true,
    ripple: INK_RIPPLE,
    channels: DRIFT_CHANNELS,
  },
  {
    // Reduced motion: a breath and a small tilt, no turn.
    id: "inkling-sway",
    fps: 30,
    duration: 6,
    morph: 0.6,
    face: "inherit",
    channels: {
      "body.r": { keys: [{ t: 0, v: SPLASH_SCALE }] },
      "body.spin": { wave: [{ amp: 0.1, period: 6 }] },
      "body.sy": { wave: [{ amp: 0.015, period: 3 }] },
    },
  },
  {
    // Jobs running: still body, round eyes looking away from the dot, a blue pop.
    id: "notify",
    duration: 2.2,
    morph: 0.5,
    face: "own",
    expression: "notify",
    channels: {
      "body.r": { keys: [{ t: 0, v: SPLASH_SCALE }] },
      notif: { keys: [{ t: 0, v: 1 }] },
      "notif.r": {
        keys: [
          { t: 0, v: 0.14 },
          { t: 0.22, v: 0.16, e: "out" },
          { t: 0.45, v: 0.15, e: "inOut" },
        ],
      },
    },
  },
  {
    // The resting face states (calm, and the sad state's body).
    id: "idle",
    fps: 30,
    duration: 2.4,
    morph: 0.45,
    face: "inherit",
    channels: { "body.r": { keys: [{ t: 0, v: SPLASH_SCALE }] } },
  },
  {
    // AUTHORING PROOF: a new state, written as data only. A double heartbeat
    // bloom: the body swells and the gaze lifts on each beat.
    id: "inkling-pulse",
    duration: 1.8,
    morph: 0.5,
    face: "inherit",
    channels: {
      "body.r": {
        keys: [
          { t: 0, v: 0.938 },
          { t: 0.12, v: 0.98, e: "out" },
          { t: 0.34, v: 0.933, e: "inOut" },
          { t: 0.46, v: 0.964, e: "out" },
          { t: 0.72, v: 0.938, e: "inOut" },
        ],
        wave: [{ amp: 0.006, period: 0.9 }],
      },
      "body.sy": {
        keys: [
          { t: 0, v: 1 },
          { t: 0.12, v: 0.975, e: "out" },
          { t: 0.34, v: 1.005, e: "inOut" },
          { t: 0.46, v: 0.985, e: "out" },
          { t: 0.72, v: 1, e: "inOut" },
        ],
      },
      "lobe.dist": {
        keys: [
          { t: 0, v: 1 },
          { t: 0.12, v: 1.07, e: "out" },
          { t: 0.4, v: 1, e: "inOut" },
        ],
      },
    },
  },
  {
    // EXTREME 1: the blot bursts into shards that fly, tumble, fall and come home.
    // `burst` is the whole animation: every fragment's position, spin, fall and
    // fade are functions of that one channel, so the timeline is four numbers.
    id: "explosion",
    duration: 2.6,
    morph: 0.2,
    face: "own",
    expression: "shock",
    channels: {
      burst: {
        keys: [
          { t: 0, v: 0 },
          { t: 0.08, v: 0 },
          { t: 0.22, v: 1, e: "in" },
          { t: 0.5, v: 1 },
          { t: 1.05, v: 0, e: "outCubic" },
        ],
      },
      "body.r": {
        keys: [
          { t: 0, v: 0.938 },
          { t: 0.22, v: 0.8, e: "out" },
          { t: 1.05, v: 0.938, e: "outCubic" },
        ],
      },
      // A wobble on landing, so the reformed blot sloshes before it settles.
      "lobe.dist": {
        keys: [
          { t: 1.05, v: 1 },
          { t: 1.24, v: 1.14, e: "out" },
          { t: 1.62, v: 0.96, e: "inOut" },
          { t: 2.2, v: 1, e: "inOut" },
        ],
      },
      "eye.alpha": {
        keys: [
          { t: 0, v: 1 },
          { t: 0.12, v: 0, e: "out" },
          { t: 0.95, v: 0, e: "in" },
          { t: 1.15, v: 1, e: "out" },
        ],
      },
    },
  },
  {
    // EXTREME 2: gravity. The body sags into a pear, its lobes hang, three drips
    // pull off the bottom and stretch, the eyes slide down and the lids drop.
    id: "droopy",
    duration: 6,
    morph: 0.9,
    face: "inherit",
    channels: {
      "body.r": { keys: [{ t: 0, v: SPLASH_SCALE }] },
      drop: {
        keys: [
          { t: 0, v: 0 },
          { t: 1.2, v: 0.86, e: "outCubic" },
          { t: 3.2, v: 1, e: "inOut" },
        ],
        wave: [{ amp: 0.03, period: 4.2 }],
      },
      "body.sy": {
        keys: [
          { t: 0, v: 1 },
          { t: 1.2, v: 1.12, e: "outCubic" },
        ],
      },
      "body.dy": {
        keys: [
          { t: 0, v: 0 },
          { t: 1.2, v: 0.12, e: "outCubic" },
        ],
      },
    },
  },
];

/** The faces this renderer shows, by id. Names match the app's expression ids. */
export const FACES: Record<string, Face> = {
  neutre: {
    gaze: { ...REST_GAZE },
    split: 15.46,
    eyes: [
      { w: 0.223, h: 0.494 },
      { w: 0.223, h: 0.494 },
    ],
  },
  // The drift body's own face: the same gaze, pulled in and recentred.
  drift: {
    gaze: { ...REST_GAZE, yaw: 15 },
    split: 10.5,
    eyes: [
      { w: 0.223, h: 0.494 },
      { w: 0.223, h: 0.494 },
    ],
  },
  notify: {
    gaze: { yaw: -21.94, pitch: -5.82, roll: -12.2 },
    split: 18.89,
    eyes: [
      { w: 0.505, h: 0.498 },
      { w: 0.505, h: 0.498 },
    ],
  },
  attentif: {
    gaze: { yaw: 4, pitch: 5, roll: -4 },
    split: 16,
    eyes: [
      { w: 0.21, h: 0.44 },
      { w: 0.21, h: 0.44 },
    ],
  },
  curieux: {
    gaze: { yaw: 16, pitch: -9, roll: -15 },
    split: 16.5,
    eyes: [
      { w: 0.24, h: 0.46, tilt: -8 },
      { w: 0.2, h: 0.38, tilt: 8 },
    ],
  },
  triste: {
    gaze: { yaw: 3, pitch: -13, roll: 0 },
    split: 16,
    eyes: [
      { w: 0.22, h: 0.4, tilt: -28 },
      { w: 0.22, h: 0.4, tilt: 28 },
    ],
  },
  heureux: {
    gaze: { yaw: 5, pitch: 9, roll: 0 },
    split: 17,
    eyes: [
      { w: 0.27, h: 0.17, tilt: 14 },
      { w: 0.27, h: 0.17, tilt: -14 },
    ],
  },
  somnolent: {
    gaze: { yaw: 6, pitch: -9, roll: -3 },
    split: 16,
    eyes: [
      { w: 0.2, h: 0.42, open: 0.42 },
      { w: 0.2, h: 0.42, open: 0.42 },
    ],
  },
  // AUTHORING PROOF: a new expression, written as data only. Stubborn: the eyes
  // narrow and their tops converge hard, the gaze drops and takes the head with it.
  entete: {
    gaze: { yaw: -6, pitch: -16, roll: 9 },
    split: 15,
    eyes: [
      { w: 0.3, h: 0.14, tilt: 34 },
      { w: 0.3, h: 0.14, tilt: -34 },
    ],
  },
  // The burst's own face: eyes driven fully open by the shock.
  shock: {
    gaze: { yaw: 4, pitch: -18, roll: 3 },
    split: 19.5,
    eyes: [
      { w: 0.38, h: 0.62 },
      { w: 0.38, h: 0.62 },
    ],
  },
};

export const STATE_BY_ID = new Map(STATES.map((state) => [state.id, state]));
