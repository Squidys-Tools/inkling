// Channels and rig in, one frame out; pure in time, so the worker, the CPU
// exporter and the preview agree. The body is an analytic outline (a signed
// distance: no sampling, nothing to re-parse); drips and shards are blobs
// blended into it. Lengths are in body radii unless a name says otherwise.
import { blinkScale, eyePoses, liveliness, type HeadGaze } from "../bot/face.ts";
import { clamp, lerp, TAU } from "../bot/math.ts";
import { SPLASH } from "./animations.ts";
import type { Channel, ChannelName, EyeSpec, Face, Keyframe, Ripple, StateData } from "./types.ts";

/** The figure view's half-extent, in body radii (158/100). */
export const HALF = 1.58;
/** The search field's smallest crop, in radii: the old EYES_VIEW 78x80. */
export const EYE_CROP = { halfW: 0.39, halfH: 0.4 };
/** How soft a drip's neck is where it meets the body, in radii. */
const NECK = 0.17;
/** Most harmonics one frame can carry; the shader's loop bound. */
const MAX_TERMS = 4;

type Term = { amp: number; freq: number; phase: number };
type Circle = { x: number; y: number; r: number };
type Frag = {
  x: number;
  y: number;
  r: number;
  ax: number;
  ay: number;
  rot: number;
  alpha: number;
};
export type Eye = {
  cx: number;
  cy: number;
  /** eye-frame unit axes, in screen space */
  ax: number;
  ay: number;
  bx: number;
  by: number;
  /** half-width and half-height before the blink */
  hw: number;
  hh: number;
  /** vertical blink squash, applied in screen space */
  k: number;
  alpha: number;
};

export type FieldFrame = {
  body: {
    base: number;
    terms: Term[];
    drips: Circle[];
    sx: number;
    sy: number;
    spin: number;
    dx: number;
    dy: number;
    alpha: number;
  };
  frags: Frag[];
  eyes: Eye[];
  eyeAlpha: number;
  notif: { x: number; y: number; r: number; notch: number } | null;
  /** crop in body radii; the body view is HALF square */
  view: { cx: number; cy: number; halfW: number; halfH: number };
  eyesOnly: boolean;
};

const BODY_VIEW = { cx: 0, cy: 0, halfW: HALF, halfH: HALF };

const DEFAULTS: Record<ChannelName, number> = {
  "body.r": 1,
  "body.sx": 1,
  "body.sy": 1,
  "body.dx": 0,
  "body.dy": 0,
  "body.spin": 0,
  "lobe.tide": 1,
  "lobe.dist": 1,
  drop: 0,
  burst: 0,
  notif: 0,
  "notif.r": 0.15,
  alpha: 1,
  "eye.alpha": 1,
};

const EASE: Record<string, (t: number) => number> = {
  linear: (t) => t,
  in: (t) => t * t,
  out: (t) => 1 - (1 - t) * (1 - t),
  inOut: (t) => (t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2),
  outCubic: (t) => 1 - (1 - t) ** 3,
  outQuint: (t) => 1 - (1 - t) ** 5,
  inOutCubic: (t) => (t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2),
  step: () => 0,
};

function keysAt(keys: Keyframe[], t: number): number {
  const first = keys[0]!;
  if (t <= first.t) return first.v;
  for (let i = 1; i < keys.length; i++) {
    const to = keys[i]!;
    if (t > to.t) continue;
    const from = keys[i - 1]!;
    const span = to.t - from.t;
    const k = span <= 0 ? 1 : (t - from.t) / span;
    return lerp(from.v, to.v, (EASE[to.e ?? "linear"] ?? EASE.linear!)(k));
  }
  return keys[keys.length - 1]!.v;
}

export function channelAt(channel: Channel | undefined, t: number, fallback: number): number {
  if (!channel) return fallback;
  let v = channel.keys?.length ? keysAt(channel.keys, t) : fallback;
  for (const wave of channel.wave ?? []) {
    v += wave.amp * Math.sin((t / wave.period + (wave.phase ?? 0)) * TAU);
  }
  return v;
}

function channelsAt(state: StateData, t: number): Record<ChannelName, number> {
  const out = { ...DEFAULTS };
  for (const name of Object.keys(DEFAULTS) as ChannelName[]) {
    out[name] = channelAt(state.channels[name], t, DEFAULTS[name]);
  }
  return out;
}

/** Smooth minimum of two signed distances: the ink's necks. */
function smin(a: number, b: number, k: number): number {
  const h = clamp(0.5 + (0.5 * (b - a)) / k);
  return lerp(b, a, h) - k * h * (1 - h);
}

/**
 * The body's signed distance in screen space (radii). The transform is inverted
 * here rather than baked into the rig, so a frame is cheap to build and the
 * shader and this function read the same numbers.
 */
export function bodySdf(frame: Pick<FieldFrame, "body">, px: number, py: number): number {
  const { sx, sy, spin, dx, dy, base, terms, drips } = frame.body;
  const x0 = px - dx;
  const y0 = py - dy;
  const c = Math.cos(spin);
  const s = Math.sin(spin);
  const x = (x0 * c + y0 * s) / sx;
  const y = (-x0 * s + y0 * c) / sy;
  const th = Math.atan2(y, x);
  let rr = base;
  for (const term of terms) rr += term.amp * Math.cos(term.freq * th + term.phase);
  let sd = Math.hypot(x, y) - rr;
  for (const drip of drips) sd = smin(sd, Math.hypot(x - drip.x, y - drip.y) - drip.r, NECK);
  return sd;
}

function inside(frame: Pick<FieldFrame, "body">, px: number, py: number): boolean {
  return bodySdf(frame, px, py) < 0;
}

/** Distance from the centre to the outline along `angle`, in radii. */
export function surfaceRadius(frame: Pick<FieldFrame, "body">, angle: number): number {
  const dx = Math.cos(angle);
  const dy = Math.sin(angle);
  let lo = 0;
  let hi = 2.4;
  for (let i = 0; i < 16; i++) {
    const mid = (lo + hi) / 2;
    if (inside(frame, mid * dx, mid * dy)) lo = mid;
    else hi = mid;
  }
  return lo;
}

function termsAt(state: StateData, c: Record<ChannelName, number>, t: number): Term[] {
  return (state.ripple ?? SPLASH).slice(0, MAX_TERMS).map((ripple: Ripple) => {
    const breath =
      ripple.period && ripple.depth
        ? 1 + Math.sin((t / ripple.period) * TAU) * ripple.depth * c["lobe.tide"]
        : 1;
    return {
      amp: ripple.amp * breath,
      freq: ripple.freq,
      phase: ripple.phase + (ripple.drift ?? 0) * TAU * t,
    };
  });
}

const DRIPS = [
  { x: -0.38, hang: 0.25 },
  { x: 0.02, hang: 1 },
  { x: 0.44, hang: 0.6 },
];

/**
 * Gravity's drips: a neck, a shaft and a bulb per strand, so each hangs as a
 * teardrop instead of a ball. At rest every circle sits inside the body and
 * melts into it; `drop` walks them out.
 */
function drips(drop: number): Circle[] {
  if (drop < 0.005) return [];
  const out: Circle[] = [];
  for (const drip of DRIPS) {
    out.push({ x: drip.x, y: 0.38 + drop * (0.2 + drip.hang * 0.05), r: 0.024 + drop * 0.028 });
    out.push({
      x: drip.x * (1 + drop * 0.14),
      y: 0.46 + drop * (0.28 + drip.hang * 0.14),
      r: 0.03 + drop * 0.035,
    });
    out.push({
      x: drip.x * (1 + drop * 0.26),
      y: 0.52 + drop * (0.34 + drip.hang * 0.26),
      r: 0.045 + drop * (0.06 + drip.hang * 0.035),
    });
  }
  // The lower half of the body swells as it gives way, so the mass reads as
  // one sagging pour rather than a ball with three stubs.
  out.push({ x: 0, y: 0.28 + drop * 0.1, r: drop * 0.15 });
  return out;
}

/** Deterministic scatter, so a burst looks the same on every replay and export. */
function rand(i: number, salt: number): number {
  const v = Math.sin(i * 12.9898 + salt * 78.233) * 43758.5453;
  return v - Math.floor(v);
}

const FRAGMENTS = 20;

function burstFragments(burst: number): Frag[] {
  if (burst <= 0.002) return [];
  const out: Frag[] = [];
  const b = clamp(burst, 0, 1);
  const fly = b * (1.15 - 0.25 * b);
  for (let i = 0; i < FRAGMENTS; i++) {
    const angle = (i / FRAGMENTS) * TAU + 0.35 + rand(i, 1) * 0.22;
    const distance = 0.38 + rand(i, 2) * 0.5;
    const r = (0.07 + rand(i, 3) * 0.1) * (1 - 0.25 * b);
    out.push({
      x: Math.cos(angle) * (distance + fly * (0.5 + rand(i, 4) * 0.9)),
      // Heavy shards fall a little as they go.
      y:
        Math.sin(angle) * (distance + fly * (0.45 + rand(i, 5) * 0.85)) +
        b * b * (0.15 + rand(i, 6) * 0.7),
      r,
      ax: 1 + rand(i, 7) * 0.9,
      ay: 1 + rand(i, 8) * 0.5,
      rot: (rand(i, 9) - 0.5) * 5 * b + (rand(i, 10) - 0.5),
      alpha: clamp(b * 1.8) * (0.6 + rand(i, 11) * 0.4),
    });
  }
  return out;
}

/** Places both eyes of `face` at `gaze`, in screen space, with the blink applied. */
function placeEyes(
  face: Face,
  gaze: HeadGaze,
  lid: number,
  drift: { x: number; y: number },
  fit: (x: number, y: number) => number,
): Omit<Eye, "alpha">[] {
  const poses = eyePoses(gaze, 1, face.split);
  const out: Omit<Eye, "alpha">[] = [];
  for (let i = 0; i < 2; i++) {
    const e = poses[i]!;
    if (e.depth <= 0.02) continue;
    const cfg: EyeSpec = face.eyes[i]!;
    const phi = ((cfg.tilt ?? 0) * Math.PI) / 180;
    const cp = Math.cos(phi);
    const sp = Math.sin(phi);
    const scale = fit(e.x, e.y);
    out.push({
      cx: e.x * scale + drift.x,
      cy: e.y * scale + drift.y,
      ax: e.a * cp + e.c * sp,
      ay: e.b * cp + e.d * sp,
      bx: -e.a * sp + e.c * cp,
      by: -e.b * sp + e.d * cp,
      hw: cfg.w / 2,
      hh: cfg.h / 2,
      k: blinkScale(Math.min(lid, cfg.open ?? 1)),
    });
  }
  return out;
}

/** A capsule's half-extents on screen once its blink squash is applied. */
function eyeBox(eye: Eye): { rx: number; ry: number } {
  const r = Math.min(eye.hw, eye.hh);
  const ux = eye.hw - r;
  const uy = eye.hh - r;
  return {
    rx: Math.abs(eye.ax) * ux + Math.abs(eye.bx) * uy + r * Math.hypot(eye.ax, eye.bx),
    ry:
      Math.abs(eye.ay * eye.k) * ux +
      Math.abs(eye.by * eye.k) * uy +
      r * Math.hypot(eye.ay * eye.k, eye.by * eye.k),
  };
}

export type EvaluateOptions = {
  t: number;
  face: Face;
  /** the pointer's gaze, mixed over the face's aim */
  look?: { yaw: number; pitch: number; mix: number; wander: number } | null;
  eyesOnly?: boolean;
};

export function evaluate(
  state: StateData,
  { t, face, look, eyesOnly = false }: EvaluateOptions,
): FieldFrame {
  const c = channelsAt(state, t);
  const drop = clamp(c.drop, 0, 1.4);
  const burst = clamp(c.burst, 0, 1);
  const body = {
    base: c["body.r"] * (1 - 0.42 * burst),
    terms: termsAt(state, c, t),
    drips: drips(drop),
    sx: c["body.sx"] * (1 + drop * 0.04),
    sy: c["body.sy"],
    spin: c["body.spin"],
    dx: c["body.dx"],
    dy: c["body.dy"],
    alpha: clamp(c.alpha),
  };

  const life = liveliness(t, { wander: look?.wander ?? 1 });
  const mix = look?.mix ?? 0;
  // Gravity takes the face with it: the head sinks as the body gives way.
  const gaze: HeadGaze = {
    yaw: lerp(face.gaze.yaw, look?.yaw ?? face.gaze.yaw, mix) + life.dYaw,
    pitch: lerp(face.gaze.pitch, look?.pitch ?? face.gaze.pitch, mix) + life.dPitch - drop * 9,
    roll: face.gaze.roll + life.dRoll,
  };
  const drift = { x: life.driftX, y: life.driftY };
  // An `own` face is placed on the resting radius: the outline breathes under it,
  // and letting the surface scale the face would pump the eyes apart.
  const steady = state.steadyFace === true;
  const fit = steady
    ? () => 1
    : (x: number, y: number) => surfaceRadius({ body }, Math.atan2(y, x));

  const eyeAlpha = clamp(c["eye.alpha"]);
  const eyes: Eye[] = placeEyes(face, gaze, life.lid, drift, fit).map((eye) => ({
    ...eye,
    alpha: eyeAlpha,
  }));

  let view = BODY_VIEW;
  if (eyesOnly) {
    if (eyes.length > 0) {
      const pad = 0.04;
      const boxes = eyes.map((eye) => {
        const b = eyeBox(eye);
        return {
          left: eye.cx - b.rx - pad,
          right: eye.cx + b.rx + pad,
          top: eye.cy - b.ry - pad,
          bottom: eye.cy + b.ry + pad,
        };
      });
      const left = Math.min(...boxes.map((b) => b.left));
      const right = Math.max(...boxes.map((b) => b.right));
      const top = Math.min(...boxes.map((b) => b.top));
      const bottom = Math.max(...boxes.map((b) => b.bottom));
      const aspect = EYE_CROP.halfH / EYE_CROP.halfW;
      const halfW = Math.max(EYE_CROP.halfW, (right - left) / 2, (bottom - top) / aspect / 2);
      const halfH = halfW * aspect;
      view = { cx: (left + right) / 2, cy: (top + bottom) / 2, halfW, halfH };
    } else {
      view = { cx: 0.25, cy: -0.48, halfW: EYE_CROP.halfW, halfH: EYE_CROP.halfH };
    }
  }

  let notif: FieldFrame["notif"] = null;
  if (c.notif > 0.5) {
    const a = (-42 * Math.PI) / 180;
    const grow = surfaceRadius({ body }, a);
    notif = {
      x: Math.cos(a) * grow,
      y: Math.sin(a) * grow,
      r: c["notif.r"],
      notch: c["notif.r"] + 0.054,
    };
  }

  return {
    body,
    frags: burstFragments(c.burst),
    eyes,
    eyeAlpha,
    notif,
    view,
    eyesOnly,
  };
}

/** Linear blend of two frames' numeric parts, for a state's fade. */
export function morphFrame(from: FieldFrame, to: FieldFrame, k: number): FieldFrame {
  if (k >= 1) return to;
  const f = clamp(k);
  const mix = (a: number, b: number) => lerp(a, b, f);
  const terms =
    from.body.terms.length === to.body.terms.length
      ? to.body.terms.map((term, i) => {
          const prev = from.body.terms[i]!;
          return {
            amp: mix(prev.amp, term.amp),
            freq: term.freq,
            phase: mix(prev.phase, term.phase),
          };
        })
      : to.body.terms;
  return {
    body: {
      base: mix(from.body.base, to.body.base),
      terms,
      drips: f < 0.5 ? from.body.drips : to.body.drips,
      sx: mix(from.body.sx, to.body.sx),
      sy: mix(from.body.sy, to.body.sy),
      spin: mix(from.body.spin, to.body.spin),
      dx: mix(from.body.dx, to.body.dx),
      dy: mix(from.body.dy, to.body.dy),
      alpha: mix(from.body.alpha, to.body.alpha),
    },
    frags: to.frags,
    eyes:
      from.eyes.length === to.eyes.length
        ? to.eyes.map((eye, i) => blendEye(from.eyes[i]!, eye, f))
        : to.eyes,
    eyeAlpha: mix(from.eyeAlpha, to.eyeAlpha),
    notif: f < 0.5 ? from.notif : to.notif,
    view: to.view,
    eyesOnly: to.eyesOnly,
  };
}

function blendEye(a: Eye, b: Eye, t: number): Eye {
  return {
    cx: lerp(a.cx, b.cx, t),
    cy: lerp(a.cy, b.cy, t),
    ax: lerp(a.ax, b.ax, t),
    ay: lerp(a.ay, b.ay, t),
    bx: lerp(a.bx, b.bx, t),
    by: lerp(a.by, b.by, t),
    hw: lerp(a.hw, b.hw, t),
    hh: lerp(a.hh, b.hh, t),
    k: lerp(a.k, b.k, t),
    alpha: lerp(a.alpha, b.alpha, t),
  };
}

export function blendFace(a: Face, b: Face, t: number): Face {
  const e = clamp(t);
  const eye = (x: EyeSpec, y: EyeSpec): EyeSpec => ({
    w: lerp(x.w, y.w, e),
    h: lerp(x.h, y.h, e),
    tilt: lerp(x.tilt ?? 0, y.tilt ?? 0, e),
    open: lerp(x.open ?? 1, y.open ?? 1, e),
  });
  return {
    gaze: {
      yaw: lerp(a.gaze.yaw, b.gaze.yaw, e),
      pitch: lerp(a.gaze.pitch, b.gaze.pitch, e),
      roll: lerp(a.gaze.roll, b.gaze.roll, e),
    },
    split: lerp(a.split, b.split, e),
    eyes: [eye(a.eyes[0], b.eyes[0]), eye(a.eyes[1], b.eyes[1])],
  };
}
