/**
 * The ink field's authoring model: everything the mascot does is a set of named
 * numeric channels over time, plus a small rig. Nothing here imports the DOM, so
 * the same data drives the shader in a worker, the CPU contour exporter and the
 * preview page.
 */

type Easing = "linear" | "in" | "out" | "inOut" | "outCubic" | "outQuint" | "inOutCubic" | "step";

export type Keyframe = { t: number; v: number; e?: Easing };

/** A sine in `t` seconds; `phase` is in turns, so 0.25 is a quarter cycle. */
type Wave = { amp: number; period: number; phase?: number };

export type Channel = { keys?: Keyframe[]; wave?: Wave[] };

const CHANNELS = [
  "body.r",
  "body.sx",
  "body.sy",
  "body.dx",
  "body.dy",
  "body.spin",
  "lobe.tide",
  "lobe.dist",
  "drop",
  "burst",
  "notif",
  "notif.r",
  "alpha",
  "eye.alpha",
] as const;

type ChannelName = (typeof CHANNELS)[number];
export type { ChannelName };

/**
 * One harmonic of the body's outline: `r += amp * cos(freq * angle + phase)`.
 * `drift` turns the phase over time, `period`/`depth` breathe the amplitude.
 */
export type Ripple = {
  amp: number;
  /** whole numbers only: anything else and the outline never closes */
  freq: number;
  phase: number;
  /** phase travel, in turns per second */
  drift?: number;
  /** amplitude breath period, seconds */
  period?: number;
  /** amplitude breath depth, as a fraction of `amp` */
  depth?: number;
};

export type StateData = {
  id: string;
  /** seconds the channel curves span; the preview scrubs within it */
  duration: number;
  /** seconds to fade in from whatever was showing before */
  morph: number;
  /**
   * Frames per second while the figure is awake. Drift is slow enough that 30
   * is indistinguishable from 60 and halves every cost that scales with frames.
   * Omit for 60.
   */
  fps?: number;
  /** `own` carries its own face (expressions cannot replace it) */
  face: "own" | "inherit";
  /** the face to show when `face` is `own` */
  expression?: string;
  /**
   * Place the face on the resting radius instead of on the outline's own. The
   * drift states set it: their lobes pass under a held face, and letting the
   * surface scale the face would pump the eyes apart.
   */
  steadyFace?: boolean;
  channels: Partial<Record<ChannelName, Channel>>;
  /** the body's outline; empty means a circle */
  ripple?: Ripple[];
};

export type EyeSpec = { w: number; h: number; tilt?: number; open?: number };

/** One face: the same four levers the old engine's expressions had. */
export type Face = {
  gaze: { yaw: number; pitch: number; roll: number };
  split: number;
  eyes: [EyeSpec, EyeSpec];
};
