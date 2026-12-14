/**
 * The prototype body model: a closed ring of vertices the animation moves in
 * screen space, instead of 64 radii sampled from one centre. Two coordinates
 * per vertex is what makes overhangs possible at all — a radial profile cannot
 * describe a tongue that hangs past the body above it.
 */

const TAU = Math.PI * 2;

type Ease = "linear" | "cubic" | "outQuint" | "inOut";

type Key = readonly [time: number, value: number, ease?: Ease];

/** A value over time, authored as keys. `loop` repeats over the anim's duration. */
export interface Track {
  keys: readonly Key[];
  loop?: boolean;
}

interface Lobe {
  /** Harmonic around the ring: 5 = five bulges. */
  n: number;
  /** Steady amplitude, in ball radii. */
  amp: number;
  /** How much the amplitude itself swings, and over what period. */
  ampDepth?: number;
  ampPeriod?: number;
  ampPhase?: number;
  /** Seconds per turn of the lobe's phase; 0 keeps it fixed. */
  period?: number;
  phase: number;
}

export interface Blob {
  lobes?: readonly Lobe[];
  /** Radians per second of whole-profile rotation. */
  spin?: number;
  breathe?: readonly [amplitude: number, period: number];
  squash?: { x: Track; y: Track };
  /** 0..1 sag of the lower body, with the top settling onto it. */
  droop?: Track;
  /** 0..1 drip tongues hanging off the rim. */
  drip?: Track;
  /** 0..1 sideways lean. */
  shear?: Track;
  /** Whole-body rotation, radian keys. */
  lean?: Track;
  /** Whole-body lift, in ball radii: the site's hop. */
  lift?: Track;
}

interface Shatter {
  /** Seconds after the state starts. */
  at: number;
  count: number;
  /** How far fragments travel, in ball radii. */
  spread: number;
  /** Radians each fragment turns while out. */
  turn: number;
  /** Seconds the burst takes to leave and return. */
  life: number;
}

interface Puff {
  at: number;
  count: number;
  /** Ball radii per second at the burst. */
  speed: number;
  life: number;
  /** Particle radius in ball radii. */
  size: number;
  /** Downward acceleration, in ball radii per second squared. */
  gravity: number;
}

export interface Anim {
  id: string;
  duration: number;
  morph: number;
  /** May an expression replace this state's face? */
  baseFace?: boolean;
  /** May a chosen body replace this state's silhouette? */
  baseBody?: boolean;
  /** Skip the radius fit, so moving lobes cannot pump the eyes apart. */
  steadyFace?: boolean;
  blinkIn?: boolean;
  body?: Blob;
  face?: FaceData;
  /** Draw the notification dot on the rim, popping in. */
  notif?: boolean;
  /** Key into the baked eye-fit table (`eyefit.generated.ts`). */
  eyefit?: string;
  shatter?: Shatter;
  puff?: Puff;
  /**
   * Draw the body through the ink field instead of as the ring: the ring and
   * these sidecars are united with a soft neck, so extremes read as liquid ink
   * rather than as separate shapes.
   */
  ink?: InkSource;
}

interface InkSource {
  /** Neck width between the body and anything joining it, in ball radii. */
  neck: number;
  /** Join the exploded fragments as droplets. */
  shards?: boolean;
  /** Join the drips hanging off the rim. */
  drops?: boolean;
  /** Swell a puddle under the body as it sags. */
  puddle?: boolean;
}

interface EyeData {
  w: number;
  h: number;
  tilt?: number;
  open?: number;
}

export interface FaceData {
  gaze: { yaw: number; pitch: number; roll: number };
  split: number;
  /** [inner, outer] */
  eyes: readonly [EyeData, EyeData];
}

/** A face after blending: the two eyes always hold concrete numbers. */
export interface Face {
  gaze: { yaw: number; pitch: number; roll: number };
  split: number;
  eyes: [
    { w: number; h: number; tilt: number; open: number },
    { w: number; h: number; tilt: number; open: number },
  ];
}

const ease = {
  linear: (t: number) => t,
  cubic: (t: number) => 1 - (1 - t) ** 3,
  outQuint: (t: number) => 1 - (1 - t) ** 5,
  inOut: (t: number) => (t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2),
} as const;

/** A track's value at `t`, or the first key's value before its first key. */
function sampleTrack(track: Track, t: number): number {
  const { keys } = track;
  const first = keys[0]!;
  if (t <= first[0]) return first[1];
  for (let i = 1; i < keys.length; i++) {
    const to = keys[i]!;
    if (t > to[0]) continue;
    const from = keys[i - 1]!;
    const span = to[0] - from[0];
    const k = span <= 0 ? 1 : (t - from[0]) / span;
    return from[1] + (to[1] - from[1]) * ease[to[2] ?? "cubic"](k);
  }
  return keys[keys.length - 1]![1];
}

const value = (channel: Track | number | undefined, t: number) =>
  typeof channel === "number" ? channel : channel ? sampleTrack(channel, t) : 0;

type LobeState = readonly [n: number, amp: number, period: number, phase: number];

/** The numbers a body draw needs, after tracks and time are resolved. */
export interface BodyState {
  lobes: readonly LobeState[];
  spin: number;
  sx: number;
  sy: number;
  droop: number;
  drip: number;
  shear: number;
  lean: number;
  lift: number;
  breath: number;
}

export function readBody(blob: Blob | undefined, t: number): BodyState {
  const breathe = blob?.breathe;
  const lobes: LobeState[] = (blob?.lobes ?? []).map((lobe) => {
    const swing = lobe.ampDepth
      ? Math.sin((t / (lobe.ampPeriod ?? 1)) * TAU + (lobe.ampPhase ?? 0)) * lobe.ampDepth
      : 0;
    return [lobe.n, lobe.amp + swing, lobe.period ? (t / lobe.period) * TAU : 0, lobe.phase];
  });
  return {
    lobes,
    spin: (blob?.spin ?? 0) * t,
    sx: blob?.squash ? value(blob.squash.x, t) : 1,
    sy: blob?.squash ? value(blob.squash.y, t) : 1,
    droop: value(blob?.droop, t),
    drip: value(blob?.drip, t),
    shear: value(blob?.shear, t),
    lean: value(blob?.lean, t),
    lift: value(blob?.lift, t),
    breath: breathe ? 1 + Math.sin((t / breathe[1]) * Math.PI * 2) * breathe[0] : 1,
  };
}

export const lerpFace = (a: Face, b: Face, t: number): Face => {
  const mix = (x: number, y: number) => x + (y - x) * t;
  const eye = (i: 0 | 1) => ({
    w: mix(a.eyes[i].w, b.eyes[i].w),
    h: mix(a.eyes[i].h, b.eyes[i].h),
    tilt: mix(a.eyes[i].tilt, b.eyes[i].tilt),
    open: mix(a.eyes[i].open, b.eyes[i].open),
  });
  return {
    gaze: {
      yaw: mix(a.gaze.yaw, b.gaze.yaw),
      pitch: mix(a.gaze.pitch, b.gaze.pitch),
      roll: mix(a.gaze.roll, b.gaze.roll),
    },
    split: mix(a.split, b.split),
    eyes: [eye(0), eye(1)],
  };
};

export const concreteFace = (data: FaceData): Face => ({
  gaze: { ...data.gaze },
  split: data.split,
  eyes: [
    {
      w: data.eyes[0].w,
      h: data.eyes[0].h,
      tilt: data.eyes[0].tilt ?? 0,
      open: data.eyes[0].open ?? 1,
    },
    {
      w: data.eyes[1].w,
      h: data.eyes[1].h,
      tilt: data.eyes[1].tilt ?? 0,
      open: data.eyes[1].open ?? 1,
    },
  ],
});

/** Lobes pair up by harmonic, so a state that drops one fades its amplitude out. */
function lerpLobes(a: BodyState["lobes"], b: BodyState["lobes"], t: number): BodyState["lobes"] {
  const out: [number, number, number, number][] = [];
  for (const [harmonic, amplitude, period, phase] of a) {
    const other = b.find((lobe) => lobe[0] === harmonic);
    let delta = other ? other[3] - phase : -phase;
    while (delta > Math.PI) delta -= TAU;
    while (delta < -Math.PI) delta += TAU;
    out.push([
      harmonic,
      amplitude + ((other?.[1] ?? 0) - amplitude) * t,
      period + ((other?.[2] ?? period) - period) * t,
      phase + delta * t,
    ]);
  }
  for (const lobe of b) {
    if (a.some((mine) => mine[0] === lobe[0])) continue;
    out.push([lobe[0], lobe[1] * t, lobe[2], lobe[3]]);
  }
  return out;
}

export const lerpBody = (a: BodyState, b: BodyState, t: number): BodyState => {
  const mix = (x: number, y: number) => x + (y - x) * t;
  return {
    lobes: lerpLobes(a.lobes, b.lobes, t),
    spin: mix(a.spin, b.spin),
    sx: mix(a.sx, b.sx),
    sy: mix(a.sy, b.sy),
    droop: mix(a.droop, b.droop),
    drip: mix(a.drip, b.drip),
    shear: mix(a.shear, b.shear),
    lean: mix(a.lean, b.lean),
    lift: mix(a.lift, b.lift),
    breath: mix(a.breath, b.breath),
  };
};
