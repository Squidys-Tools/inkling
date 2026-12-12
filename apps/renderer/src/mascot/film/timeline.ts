// The mascot as authored data: a film is a set of keyframed tracks over time,
// not code. Every surface plays a film; the baker expands a film into frames and
// the preview scrubs it. Pure and SSR-safe: no canvas, no window.

import type { StateId } from "../bot/states";

export const EASINGS = {
  linear: (k: number) => k,
  hold: () => 0,
  easeIn: (k: number) => k * k * k,
  easeOut: (k: number) => 1 - (1 - k) ** 3,
  easeInOut: (k: number) => (k < 0.5 ? 4 * k * k * k : 1 - (-2 * k + 2) ** 3 / 2),
  easeOutQuint: (k: number) => 1 - (1 - k) ** 5,
  easeOutBack: (k: number) => 1 + 2.7 * (k - 1) ** 3 + 1.7 * (k - 1) ** 2,
  easeOutElastic: (k: number) =>
    k === 0 || k === 1 ? k : 2 ** (-9 * k) * Math.sin((k * 10 - 0.75) * ((2 * Math.PI) / 3)) + 1,
} as const;

type EasingName = keyof typeof EASINGS;

/** Continuous body parameters a track may drive. */
type ParamId =
  | "sag"
  | "drip"
  | "overhang"
  | "lean"
  | "squash"
  | "burst"
  | "scatter"
  | "spin"
  | "eyeOpen";

const PARAM_RANGE: Record<ParamId, [number, number]> = {
  sag: [0, 1],
  drip: [0, 1],
  overhang: [-1, 1],
  lean: [-1, 1],
  squash: [0, 0.6],
  burst: [0, 1],
  scatter: [0, 1],
  spin: [-1, 1],
  eyeOpen: [0, 1],
};

type NumericTarget = ParamId;
export type Target = NumericTarget | "state" | "expression";

/** A face id from `faces.ts`. */
type ExpressionId = string;

export interface Keyframe {
  /** Seconds from the film's start. */
  t: number;
  value: number | StateId | ExpressionId;
  /** Easing of the segment that starts at this key. */
  ease?: EasingName;
}

export interface Track {
  target: Target;
  keys: Keyframe[];
  /** Amplitude multiplier applied after interpolation. */
  gain?: number;
}

export interface Film {
  id: string;
  duration: number;
  loop: boolean;
  /** Base pose the shot tracks start from. */
  state: StateId;
  expression: ExpressionId;
  /** Held look in degrees, for surfaces that fix the head. */
  look?: { yaw: number; pitch: number };
  tracks: Track[];
}

export type Params = Record<ParamId, number>;

export interface FilmFrame {
  /** Film time, already wrapped for looping films. */
  t: number;
  state: StateId;
  expression: ExpressionId;
  params: Params;
}

const ZERO_PARAMS: Params = {
  sag: 0,
  drip: 0,
  overhang: 0,
  lean: 0,
  squash: 0,
  burst: 0,
  scatter: 0,
  spin: 0,
  eyeOpen: 1,
};

export function wrapTime(film: Film, t: number): number {
  if (!film.loop || film.duration <= 0) return Math.max(0, t);
  const w = t % film.duration;
  return w < 0 ? w + film.duration : w;
}

/** The keyed value at `t`: numeric tracks interpolate, string tracks hold. */
function valueAt(track: Track, t: number): number | StateId | ExpressionId | undefined {
  const keys = track.keys;
  if (keys.length === 0) return undefined;
  if (t <= keys[0]!.t) return keys[0]!.value;
  const last = keys[keys.length - 1]!;
  if (t >= last.t) return last.value;
  for (let i = 0; i < keys.length - 1; i++) {
    const from = keys[i]!;
    const to = keys[i + 1]!;
    if (t < from.t || t >= to.t) continue;
    if (typeof from.value !== "number" || typeof to.value !== "number") return from.value;
    const span = to.t - from.t;
    const k = span <= 0 ? 1 : (t - from.t) / span;
    const eased = (EASINGS[from.ease ?? "easeInOut"] ?? EASINGS.easeInOut)(k);
    return from.value + (to.value - from.value) * eased;
  }
  return last.value;
}

export function evaluate(film: Film, time: number): FilmFrame {
  const t = wrapTime(film, time);
  let state = film.state;
  let expression = film.expression;
  const params = { ...ZERO_PARAMS };
  for (const track of film.tracks) {
    const value = valueAt(track, t);
    if (value === undefined) continue;
    if (track.target === "state" && typeof value === "string") state = value as StateId;
    else if (track.target === "expression" && typeof value === "string")
      expression = value as ExpressionId;
    else if (typeof value === "number") params[track.target as ParamId] = value * (track.gain ?? 1);
  }
  for (const key of Object.keys(params) as ParamId[]) {
    const [lo, hi] = PARAM_RANGE[key];
    params[key] = Math.min(hi, Math.max(lo, params[key]));
  }
  return { t, state, expression, params };
}

/** A track is a list of keys; this is the shorthand the catalog uses to author one. */
export const track = (target: Target, keys: Keyframe[], gain?: number): Track => ({
  target,
  keys: [...keys].sort((a, b) => a.t - b.t),
  gain,
});
