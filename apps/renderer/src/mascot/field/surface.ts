/* oxlint-disable unicorn/require-post-message-target-origin -- a Worker port has no origin to target. */
/**
 * One mascot surface: a canvas that a worker draws into. The main thread only
 * sends events (pose, pointer gaze, visibility); the clock and the GL calls live
 * in the worker, so a moving figure costs the main thread nothing per frame.
 *
 * Falls back to drawing here when the page has no OffscreenCanvas.
 */
import { FieldCanvas } from "./canvas.ts";
import { FieldPlayer, type FieldHost, type FieldLook, type FieldPose } from "./player.ts";
import type { Face, StateData } from "./types.ts";

export type SurfaceOptions = {
  /** the search field's eyes-only crop */
  eyesOnly?: boolean;
  /** keep moving for as long as it is on screen (the site's pointer-follow blots) */
  live?: boolean;
  ink?: string;
  inkPainter?: boolean;
};

export type SurfaceMessage =
  | { type: "init"; canvas: OffscreenCanvas; ink?: string }
  | { type: "size"; width: number; height: number }
  | { type: "pose"; pose: FieldPose }
  | { type: "look"; look: FieldLook | null }
  | { type: "wake" }
  | { type: "visible"; value: boolean }
  | { type: "live"; value: boolean }
  | { type: "flags"; reduced: boolean; hidden: boolean }
  | { type: "speed"; value: number }
  | { type: "ink"; value: string }
  | { type: "data"; states: StateData[]; faces: Record<string, Face> }
  | { type: "stats" };

const browserHost: FieldHost = {
  requestFrame: (callback) => requestAnimationFrame(callback),
  cancelFrame: (handle) => cancelAnimationFrame(handle),
  reducedMotion: () =>
    typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches,
  hidden: () => typeof document !== "undefined" && document.hidden,
};

const hostEnvironment = (listen: () => void) => {
  const query = window.matchMedia("(prefers-reduced-motion: reduce)");
  query.addEventListener("change", listen);
  document.addEventListener("visibilitychange", listen);
  return () => {
    query.removeEventListener("change", listen);
    document.removeEventListener("visibilitychange", listen);
  };
};

export class FieldSurface {
  private worker: Worker | null = null;
  private localCanvas: FieldCanvas | null = null;
  private local: FieldPlayer | null = null;
  private attachment: { setVisible: (visible: boolean) => void; detach: () => void } | null = null;
  private cleanups: (() => void)[] = [];
  private disposed = false;
  private pose: FieldPose;
  private look: FieldLook | null = null;
  private visible = false;
  private width = 0;
  private height = 0;

  constructor(
    private readonly canvas: HTMLCanvasElement,
    private readonly options: SurfaceOptions,
    pose: FieldPose,
  ) {
    this.pose = pose;
    this.attach();
    // Prototype instrumentation: the benchmark reads produced frames from here.
    if (!options.eyesOnly) {
      const scope = globalThis as {
        __inklingFieldStats?: () => Promise<number>;
        __inklingFieldSurfaces?: {
          width: number;
          stats: () => Promise<number>;
          visible: () => boolean;
        }[];
      };
      const entry = {
        width: 0,
        stats: () => this.stats(),
        visible: () => this.visible,
      };
      scope.__inklingFieldSurfaces ??= [];
      scope.__inklingFieldSurfaces.push(entry);
      scope.__inklingFieldStats = () => this.stats();
      this.entry = entry;
    }
  }

  private post(message: SurfaceMessage) {
    this.worker?.postMessage(message);
  }

  private attach() {
    const canTransfer =
      typeof Worker !== "undefined" && typeof this.canvas.transferControlToOffscreen === "function";
    if (!canTransfer) {
      this.attachLocal();
      return;
    }
    const worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
    this.worker = worker;
    worker.onmessage = (event: MessageEvent<{ type: string; frames?: number }>) => {
      if (event.data.type === "stats" && event.data.frames !== undefined) {
        this.pendingStats?.(event.data.frames);
        this.pendingStats = null;
      }
    };
    const offscreen = this.canvas.transferControlToOffscreen();
    worker.postMessage(
      { type: "init", canvas: offscreen, ink: this.options.ink } satisfies SurfaceMessage,
      [offscreen],
    );
    worker.postMessage({
      type: "flags",
      reduced: browserHost.reducedMotion(),
      hidden: browserHost.hidden(),
    } satisfies SurfaceMessage);
    worker.postMessage({ type: "pose", pose: this.pose } satisfies SurfaceMessage);
    worker.postMessage({
      type: "live",
      value: this.options.live ?? false,
    } satisfies SurfaceMessage);
    if (this.width > 0) {
      worker.postMessage({
        type: "size",
        width: this.width,
        height: this.height,
      } satisfies SurfaceMessage);
    }
    worker.postMessage({ type: "visible", value: this.visible } satisfies SurfaceMessage);
    this.cleanups.push(
      hostEnvironment(() =>
        worker.postMessage({
          type: "flags",
          reduced: browserHost.reducedMotion(),
          hidden: browserHost.hidden(),
        } satisfies SurfaceMessage),
      ),
    );
  }

  private attachLocal() {
    const painter = new FieldCanvas(this.canvas, { ink: this.options.ink });
    this.localCanvas = painter;
    if (this.width > 0) painter.resize(this.width, this.height);
    const player = new FieldPlayer(browserHost, this.pose, hostEnvironment);
    this.local = player;
    const attachment = player.attach(painter, {
      live: this.options.live,
      eyesOnly: this.options.eyesOnly ?? false,
    });
    this.attachment = attachment;
    if (this.visible) attachment.setVisible(true);
    this.cleanups.push(() => painter.dispose());
    player.setLook(this.look);
  }

  private pendingStats: ((frames: number) => void) | null = null;
  private entry: { width: number } | null = null;

  /** Frames the worker has painted since the last call (measurement only). */
  stats(): Promise<number> {
    if (!this.worker) return Promise.resolve(0);
    return new Promise((resolve) => {
      this.pendingStats = resolve;
      this.post({ type: "stats" });
      setTimeout(() => {
        if (this.pendingStats === resolve) {
          this.pendingStats = null;
          resolve(0);
        }
      }, 1000);
    });
  }

  setSize(width: number, height: number) {
    if (width === this.width && height === this.height) return;
    this.width = width;
    this.height = height;
    if (this.entry) this.entry.width = width;
    if (this.worker) {
      this.post({ type: "size", width, height });
      return;
    }
    this.localCanvas?.resize(width, height);
  }

  setVisible(visible: boolean) {
    if (visible === this.visible) return;
    this.visible = visible;
    if (this.worker) {
      this.post({ type: "visible", value: visible });
      return;
    }
    this.attachment?.setVisible(visible);
  }

  setPose(pose: FieldPose) {
    if (pose.state === this.pose.state && pose.expression === this.pose.expression) return;
    this.pose = pose;
    if (this.worker) {
      this.post({ type: "pose", pose });
      return;
    }
    this.local?.setPose(pose);
  }

  setLook(look: FieldLook | null) {
    this.look = look;
    if (this.worker) {
      this.post({ type: "look", look });
      return;
    }
    this.local?.setLook(look);
  }

  wake() {
    if (this.worker) {
      this.post({ type: "wake" });
      return;
    }
    this.local?.wake();
  }

  setLive(value: boolean) {
    if (this.worker) {
      this.post({ type: "live", value });
      return;
    }
    this.attachment?.setVisible(this.visible);
  }

  /** The preview's hot reload: replace the animation data, keep the clock. */
  setData(states: StateData[], faces: Record<string, Face>) {
    if (this.worker) {
      this.post({ type: "data", states, faces });
      return;
    }
    this.local?.setData(states, faces);
  }

  dispose() {
    if (this.disposed) return;
    this.disposed = true;
    for (const cleanup of this.cleanups) cleanup();
    this.cleanups = [];
    this.attachment?.detach();
    this.worker?.terminate();
    this.worker = null;
    this.local = null;
  }
}
