/**
 * Drives one ink field and hands its frames to whatever draws them. The same
 * player runs inside a worker (the app and the site) and on the main thread (the
 * fallback and the CPU exporter), so there is one clock and one state machine.
 */
import { clamp, easings, lerp } from "../bot/math.ts";
import { FACES, STATE_BY_ID, STATES } from "./animations.ts";
import {
  blendFace,
  evaluate,
  morphFrame,
  type EvaluateOptions,
  type FieldFrame,
} from "./evaluate.ts";
import type { Face, StateData } from "./types.ts";

export type FieldPose = { state: string; expression: string };
export type FieldLook = { yaw: number; pitch: number; mix: number; wander: number };

export type FieldHost = {
  requestFrame: (callback: (ms: number) => void) => number;
  cancelFrame: (handle: number) => void;
  reducedMotion: () => boolean;
  hidden: () => boolean;
};

/** Longest the figure keeps moving after a change; after that it rests on its frame. */
const WAKE_MS = 4000;
const MAX_STEP = 0.064;
const SETTLE = 1;
const LOOK_MORPH = 0.4;
const FACE_MORPH = 0.45;

export type FieldSink = { draw: (frame: FieldFrame) => void };

type Painter = { sink: FieldSink; visible: boolean; live: boolean; eyesOnly: boolean };

export class FieldPlayer {
  private states = new Map(STATE_BY_ID);
  private faces: Record<string, Face> = FACES;
  private pose: FieldPose;
  private look: FieldLook | null = null;
  private lookFrom: FieldLook | null = null;
  private lookAt = -10;
  private start = 0;
  private morphFrom: FieldFrame | null = null;
  private morphStart = 0;
  private faceFrom: Face | null = null;
  private faceStart = -10;
  private clock = 0;
  private last = 0;
  private handle = 0;
  private running = false;
  private awakeMs = 0;
  private sincePaint = 0;
  private painters = new Set<Painter>();
  private primary: Painter | null = null;
  private shown: FieldFrame | null = null;
  private speed = 1;
  private unsubscribe: (() => void) | null = null;

  constructor(
    private readonly host: FieldHost,
    pose: FieldPose,
    private readonly onEnvironment: ((listen: () => void) => () => void) | null = null,
  ) {
    this.pose = pose;
  }

  /** New animation data, already live: the preview's hot reload path. */
  setData(states: StateData[], faces: Record<string, Face>) {
    this.states = new Map(states.map((state) => [state.id, state]));
    this.faces = faces;
    this.morphFrom = null;
    this.shown = this.frameFor(false);
    this.paint();
  }

  private state(): StateData {
    return this.states.get(this.pose.state) ?? this.states.values().next().value ?? STATES[0]!;
  }

  private targetFace(): Face {
    const state = this.state();
    const id = state.face === "own" ? (state.expression ?? "neutre") : this.pose.expression;
    return this.faces[id] ?? this.faces.neutre ?? Object.values(this.faces)[0]!;
  }

  private faceAt(now: number): Face {
    const to = this.targetFace();
    if (!this.faceFrom) return to;
    const k = (now - this.faceStart) / FACE_MORPH;
    if (k >= 1) {
      this.faceFrom = null;
      return to;
    }
    return blendFace(this.faceFrom, to, easings.easeOutQuint(clamp(k)));
  }

  private lookAtTime(now: number): FieldLook | null {
    if (!this.lookFrom) return this.look;
    const k = (now - this.lookAt) / LOOK_MORPH;
    const to = this.look;
    if (!to || k >= 1) {
      this.lookFrom = null;
      return to;
    }
    const t = easings.easeOutQuint(clamp(k));
    return {
      yaw: lerp(this.lookFrom.yaw, to.yaw, t),
      pitch: lerp(this.lookFrom.pitch, to.pitch, t),
      mix: lerp(this.lookFrom.mix, to.mix, t),
      wander: lerp(this.lookFrom.wander, to.wander, t),
    };
  }

  private options(eyesOnly: boolean): EvaluateOptions {
    const t = Math.max(0, this.clock - this.start);
    return { t, face: this.faceAt(this.clock), look: this.lookAtTime(this.clock), eyesOnly };
  }

  private frameFor(eyesOnly: boolean): FieldFrame {
    const state = this.state();
    const next = evaluate(state, this.options(eyesOnly));
    if (!this.morphFrom) return next;
    const k = (this.clock - this.morphStart) / Math.max(0.01, state.morph);
    if (k >= 1) {
      this.morphFrom = null;
      return next;
    }
    return morphFrame(this.morphFrom, next, easings.easeOutQuint(clamp(k)));
  }

  attach(
    sink: FieldSink,
    { live = false, eyesOnly = false }: { live?: boolean; eyesOnly?: boolean } = {},
  ) {
    const painter: Painter = { sink, visible: false, live, eyesOnly };
    this.painters.add(painter);
    this.primary ??= painter;
    this.unsubscribe ??= this.onEnvironment ? this.onEnvironment(() => this.refresh()) : null;
    return {
      setVisible: (visible: boolean) => {
        const shown = visible && !painter.visible;
        painter.visible = visible;
        if (visible) this.drawOne(painter);
        if (shown) this.wake();
        else this.sync();
      },
      setLive: (value: boolean) => {
        painter.live = value;
        this.sync();
      },
      detach: () => {
        this.painters.delete(painter);
        if (this.primary === painter) this.primary = null;
        this.sync();
        if (this.painters.size > 0) return;
        this.unsubscribe?.();
        this.unsubscribe = null;
      },
    };
  }

  wake() {
    this.awakeMs = Math.max(this.awakeMs, WAKE_MS);
    this.sync();
  }

  setPose(pose: FieldPose) {
    if (pose.state === this.pose.state && pose.expression === this.pose.expression) return;
    this.morphFrom = this.frameFor(false);
    this.morphStart = this.clock;
    if (pose.state !== this.pose.state) this.start = this.clock;
    if (pose.expression !== this.pose.expression) {
      this.faceFrom = this.faceAt(this.clock);
      this.faceStart = this.clock;
    }
    this.pose = pose;
    this.wake();
    this.settle();
  }

  setLook(look: FieldLook | null) {
    if (look && !Number.isFinite(look.yaw + look.pitch + look.mix + look.wander)) return;
    this.lookFrom = this.lookAtTime(this.clock);
    this.lookAt = this.clock;
    this.look = look;
    this.wake();
    this.settle();
  }

  /** The single-canvas case (one worker per canvas): visibility in, no handle out. */
  attachVisible(visible: boolean) {
    const painter = this.primary;
    if (!painter) return;
    const shown = visible && !painter.visible;
    painter.visible = visible;
    if (visible) this.drawOne(painter);
    if (shown) this.wake();
    else this.sync();
  }

  setLive(value: boolean) {
    for (const painter of this.painters) painter.live = value;
    this.sync();
  }

  /** Re-read environment flags that arrived as messages. */
  refreshNow() {
    this.refresh();
  }

  setSpeed(speed: number) {
    this.speed = speed;
  }

  private drawOne(painter: Painter) {
    const frame = this.frameFor(painter.eyesOnly);
    this.shown = frame;
    painter.sink.draw(frame);
  }

  /** Seeks the clock, for the preview's scrubber and slow motion. */
  seek(seconds: number) {
    this.clock = seconds;
    this.start = 0;
    this.morphFrom = null;
    this.shown = this.frameFor(false);
    this.paint();
  }

  get current(): FieldFrame | null {
    return this.shown;
  }

  private refresh() {
    this.sync();
    if (this.running) return;
    this.shown = this.frameFor(false);
    this.paint();
  }

  private settle() {
    if (this.running) return;
    this.shown = this.frameFor(false);
    this.paint();
  }

  private sync() {
    const shownPainters = [...this.painters].filter((painter) => painter.visible);
    const wanted =
      !this.host.reducedMotion() &&
      !this.host.hidden() &&
      shownPainters.length > 0 &&
      (this.awakeMs > 0 || shownPainters.some((painter) => painter.live));
    if (wanted === this.running) return;
    this.running = wanted;
    if (wanted) {
      this.last = 0;
      this.handle = this.host.requestFrame(this.tick);
    } else {
      this.host.cancelFrame(this.handle);
    }
  }

  private readonly tick = (ms: number) => {
    this.handle = this.host.requestFrame(this.tick);
    const elapsed = this.last ? ms - this.last : 0;
    const step = Math.min(elapsed / 1000, MAX_STEP);
    this.last = ms;
    this.clock += step * this.speed;
    // A state can be authored at a lower frame rate: the clock still advances
    // by real time, so slowing the paint changes nothing but the frame count.
    const budget = 1000 / (this.state().fps ?? 60);
    this.sincePaint += elapsed;
    if (this.sincePaint >= budget - 1) {
      this.sincePaint = 0;
      this.paint();
    }
    this.awakeMs = Math.max(0, this.awakeMs - elapsed);
    if (this.awakeMs === 0) this.sync();
  };

  private paint() {
    const shown = [...this.painters].filter((painter) => painter.visible);
    const bodyPainters = shown.filter((painter) => !painter.eyesOnly);
    const eyePainters = shown.filter((painter) => painter.eyesOnly);
    const body = bodyPainters.length > 0 ? this.frameFor(false) : null;
    const eyes = eyePainters.length > 0 ? this.frameFor(true) : null;
    if (body) this.shown = body;
    for (const painter of bodyPainters) if (body) painter.sink.draw(body);
    for (const painter of eyePainters) if (eyes) painter.sink.draw(eyes);
  }

  /** Reduced motion: a change paints the final pose once, and nothing runs. */
  restBefore() {
    if (this.host.reducedMotion()) this.clock -= SETTLE;
  }
}
