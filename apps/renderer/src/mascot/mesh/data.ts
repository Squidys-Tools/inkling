/**
 * The prototype's whole animation library, as data: no functions, no engine
 * flags to reconcile. An expression is one face row; a state is one `Anim`
 * object whose body channels are tracks. Authoring means editing this file and
 * watching the lab page hot-reload it.
 */
import { type Anim, type FaceData, type Track } from "./rig";

const REST_GAZE = { yaw: 28.49, pitch: 28.62, roll: -13 };
const EYE_W = 0.223;
const EYE_H = 0.494;
const eye = (w: number, h: number, tilt = 0, open = 1) => ({ w, h, tilt, open });
const pair = (
  w: number,
  h: number,
  tilt = 0,
  open = 1,
): [FaceData["eyes"][0], FaceData["eyes"][1]] => [eye(w, h, tilt, open), eye(w, h, -tilt, open)];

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
  | "somnolent"
  | "moue";

export const FACES: Record<ExpressionId, FaceData> = {
  neutre: { gaze: { ...REST_GAZE }, split: 15.46, eyes: pair(EYE_W, EYE_H) },
  attentif: { gaze: { yaw: 4, pitch: 5, roll: -4 }, split: 16, eyes: pair(0.21, 0.44) },
  surpris: { gaze: { yaw: 3, pitch: -3, roll: 0 }, split: 19, eyes: pair(0.45, 0.47) },
  excite: { gaze: { yaw: 6, pitch: -14, roll: 0 }, split: 19.5, eyes: pair(0.4, 0.56, -10) },
  heureux: { gaze: { yaw: 5, pitch: 9, roll: 0 }, split: 17, eyes: pair(0.27, 0.17, 14) },
  hilare: { gaze: { yaw: 4, pitch: 14, roll: 0 }, split: 18, eyes: pair(0.34, 0.13, 20) },
  colere: { gaze: { yaw: 3, pitch: 7, roll: 0 }, split: 17, eyes: pair(0.34, 0.15, 30) },
  triste: { gaze: { yaw: 3, pitch: -13, roll: 0 }, split: 16, eyes: pair(0.22, 0.4, -28) },
  effraye: { gaze: { yaw: 2, pitch: -20, roll: 0 }, split: 20.5, eyes: pair(0.4, 0.6) },
  mefiant: {
    gaze: { yaw: 12, pitch: 6, roll: -6 },
    split: 16,
    eyes: [eye(0.21, 0.4), eye(0.22, 0.15)] as FaceData["eyes"],
  },
  confus: {
    gaze: { yaw: -14, pitch: 3, roll: 8 },
    split: 16.5,
    eyes: [eye(0.2, 0.44, -18), eye(0.28, 0.17, 14)] as FaceData["eyes"],
  },
  curieux: {
    gaze: { yaw: 16, pitch: -9, roll: -15 },
    split: 16.5,
    eyes: [eye(0.24, 0.46, -8), eye(0.2, 0.38, -8)] as FaceData["eyes"],
  },
  fier: { gaze: { yaw: 5, pitch: 17, roll: 0 }, split: 17, eyes: pair(0.3, 0.15, 18) },
  timide: { gaze: { yaw: -19, pitch: -14, roll: -7 }, split: 14, eyes: pair(0.17, 0.3) },
  blase: { gaze: { yaw: -22, pitch: 2, roll: 0 }, split: 16, eyes: pair(0.3, 0.12) },
  somnolent: { gaze: { yaw: 6, pitch: -9, roll: -3 }, split: 16, eyes: pair(0.2, 0.42, 0, 0.42) },
  // NEW EXPRESSION — a small, downturned pout: the lowered lid carries it, and
  // the inner eye is shorter so the pair reads as turned down at the middle.
  moue: {
    gaze: { yaw: -4, pitch: -20, roll: -6 },
    split: 12.5,
    eyes: [eye(0.19, 0.28, -34, 0.8), eye(0.23, 0.36, -30, 0.9)] as FaceData["eyes"],
  },
};

/** The splash body's rest lobes: the five bulges the ink blot is drawn with. */
const SPLASH_LOBES = [
  { n: 5, amp: 0.09, phase: 0.8 },
  { n: 2, amp: 0.05, phase: 2.0 },
];

/** `inkling-drift`'s body, as amplitudes that each swell and fade on their own clock. */
const DRIFT_LOBES = [
  { n: 5, amp: 0.033, ampDepth: 0.019, ampPeriod: 14, ampPhase: 0, period: 26, phase: 0.8 },
  { n: 3, amp: 0.024, ampDepth: 0.013, ampPeriod: 10, ampPhase: 2.1, period: -17, phase: 2.0 },
  { n: 2, amp: 0.018, ampDepth: 0.0096, ampPeriod: 21, ampPhase: 4.2, period: 0, phase: 2.0 },
  { n: 7, amp: 0.0072, ampDepth: 0.0036, ampPeriod: 6, ampPhase: 1.3, period: 8, phase: 0 },
];

const DRIFT_FACE: FaceData = {
  gaze: { ...REST_GAZE, yaw: 15 },
  split: 10.5,
  eyes: pair(EYE_W, EYE_H),
};

const key = (keys: readonly (readonly [number, number, string?])[]): Track => ({
  keys: keys as Track["keys"],
});

export const ANIMS: Record<string, Anim> = {
  drift: {
    id: "drift",
    duration: 24,
    morph: 0.8,
    eyefit: "inkling-drift-faced",
    body: { lobes: DRIFT_LOBES, spin: (Math.PI * 2) / 24 },
    face: DRIFT_FACE,
  },
  // `drift` with a replaceable face: the welcome screens and the README loop.
  welcome: {
    id: "welcome",
    duration: 24,
    morph: 0.8,
    baseFace: true,
    steadyFace: true,
    eyefit: "inkling-drift-faced",
    body: { lobes: DRIFT_LOBES, spin: (Math.PI * 2) / 24 },
    face: DRIFT_FACE,
  },
  // The site's hover: the blot hops on the spot while its face turns excited. The
  // hop is a track, and the page runs this state at 1.6x speed, as the shipped
  // site does.
  "site-hover": {
    id: "site-hover",
    duration: 1.1,
    morph: 0.3,
    baseFace: true,
    eyefit: "inkling-drift-faced",
    body: {
      lobes: DRIFT_LOBES,
      spin: (Math.PI * 2) / 24,
      breathe: [0.012, 0.55],
      lift: key([
        [0, 0],
        [0.18, 0.185, "outQuint"],
        [0.42, 0, "inOut"],
        [0.62, 0.1, "outQuint"],
        [0.78, 0, "inOut"],
        [1.1, 0],
      ]),
      squash: {
        x: key([
          [0, 1],
          [0.18, 1.05, "outQuint"],
          [0.42, 0.98, "inOut"],
          [0.62, 1.03, "outQuint"],
          [0.78, 1, "inOut"],
          [1.1, 1],
        ]),
        y: key([
          [0, 1],
          [0.18, 1.05, "outQuint"],
          [0.42, 0.98, "inOut"],
          [0.62, 1.03, "outQuint"],
          [0.78, 1, "inOut"],
          [1.1, 1],
        ]),
      },
    },
  },
  // One eye shut, as a wide dash: the site's wink button.
  wink: {
    id: "wink",
    duration: 1.6,
    morph: 0.3,
    blinkIn: true,
    body: { lobes: SPLASH_LOBES },
    face: {
      gaze: { yaw: -5.37, pitch: 4.55, roll: 6.7 },
      split: 16.25,
      eyes: [eye(0.236, 0.464), eye(0.447, 0.089)],
    },
  },
  // Background jobs: the still splash body with a notification dot.
  notify: {
    id: "notify",
    duration: 2.2,
    morph: 0.5,
    baseBody: true,
    eyefit: "notify",
    body: { lobes: SPLASH_LOBES, breathe: [0.002, 4] },
    notif: true,
    face: {
      gaze: { yaw: -21.94, pitch: -5.82, roll: -12.2 },
      split: 18.89,
      eyes: pair(0.505, 0.498),
    },
  },
  // Capture failed: the same still body, and the sad face on top.
  idle: {
    id: "idle",
    duration: 2.4,
    morph: 0.45,
    baseFace: true,
    eyefit: "idle",
    body: { lobes: SPLASH_LOBES, breathe: [0.002, 4] },
  },
  // Reduced motion: a slow lean and breath, painted once at its final pose.
  sway: {
    id: "sway",
    duration: 6,
    morph: 0.6,
    baseFace: true,
    eyefit: "inkling-sway",
    body: {
      lobes: SPLASH_LOBES,
      breathe: [0.015, 3],
      lean: key([
        [0, -0.1],
        [1.5, 0.04],
        [3, 0.1],
        [4.5, -0.04],
        [6, -0.1],
      ]),
    },
  },
  // EXTREME — the blot bursts into disjoint fragments with an ink puff, then
  // reforms. Fragments are mesh behaviour: each cluster is a rigid piece of ring.
  explosion: {
    id: "explosion",
    duration: 2.4,
    morph: 0.3,
    body: { lobes: SPLASH_LOBES },
    face: { gaze: { yaw: 4, pitch: 6, roll: 0 }, split: 18.5, eyes: pair(0.34, 0.42) },
    shatter: { at: 0.35, count: 9, spread: 0.34, turn: 0.9, life: 1.25 },
    puff: { at: 0.35, count: 22, speed: 0.95, life: 0.95, size: 0.042, gravity: 0.32 },
    // The fragments leave as ink droplets, each still strung to the body until it
    // is too far to hold on, then they come back and the blot closes again.
    ink: { neck: 0.07, shards: true },
  },
  // EXTREME — the blot sags, drips off the rim and pools, then pulls itself up.
  droop: {
    id: "droop",
    duration: 7,
    morph: 0.9,
    body: {
      lobes: [
        { n: 5, amp: 0.06, ampDepth: 0.02, ampPeriod: 5, ampPhase: 0, period: 11, phase: 0.8 },
        { n: 2, amp: 0.03, phase: 2.0 },
      ],
      droop: key([
        [0, 0],
        [1.2, 0.16],
        [3.2, 0.9],
        [4.8, 0.9],
        [6.2, 0.1],
        [7, 0],
      ]),
      drip: key([
        [0, 0],
        [1.6, 0],
        [3.4, 0.85],
        [4.9, 0.85],
        [6.2, 0.1],
        [7, 0],
      ]),
      squash: {
        x: key([
          [0, 1],
          [3.2, 1.14],
          [4.9, 1.14],
          [7, 1],
        ]),
        y: key([
          [0, 1],
          [3.2, 0.9],
          [4.9, 0.9],
          [7, 1],
        ]),
      },
    },
    face: FACES.triste,
    ink: { neck: 0.09, drops: true, puddle: true },
  },
  // NEW STATE — the blot settles into a puddle and stays there, dripping
  // slowly. Authored only as data: tracks, a face row and a product mapping.
  puddle: {
    id: "puddle",
    duration: 9,
    morph: 1,
    baseFace: true,
    body: {
      lobes: [
        { n: 5, amp: 0.05, ampDepth: 0.02, ampPeriod: 6, ampPhase: 0, period: 15, phase: 0.8 },
        { n: 2, amp: 0.02, phase: 2.0 },
      ],
      droop: key([
        [0, 0.82],
        [4.5, 0.92],
        [9, 0.82],
      ]),
      drip: key([
        [0, 0.55],
        [2.2, 1],
        [5.2, 0.5],
        [7.4, 0.95],
        [9, 0.55],
      ]),
      squash: {
        x: key([
          [0, 1.12],
          [4.5, 1.18],
          [9, 1.12],
        ]),
        y: key([
          [0, 0.92],
          [4.5, 0.86],
          [9, 0.92],
        ]),
      },
    },
    face: FACES.moue,
    ink: { neck: 0.09, drops: true, puddle: true },
  },
};

/** Sidebar mood → the anim and face the mesh player shows. */
export function meshPoseFor(
  mood: {
    busy: boolean;
    face: "calm" | "attentive" | "curious" | "sad";
  },
  reducedMotion: boolean,
): { anim: string; face: ExpressionId } {
  const face: ExpressionId =
    mood.face === "sad"
      ? "triste"
      : mood.face === "attentive"
        ? "attentif"
        : mood.face === "curious"
          ? "curieux"
          : "neutre";
  return {
    anim: mood.face === "sad" ? "idle" : mood.busy ? "notify" : reducedMotion ? "sway" : "drift",
    face,
  };
}
