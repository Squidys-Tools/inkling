/// <reference lib="webworker" />
/**
 * The mascot's frame producer. Owns the GL context and the clock, so a moving
 * figure never touches the main thread's frame budget. Everything that enters is
 * an event: a pose change, a pointer's gaze, visibility, reduced motion.
 */
import { FieldCanvas } from "./canvas.ts";
import { FieldPlayer, type FieldHost } from "./player.ts";
import type { SurfaceMessage } from "./surface.ts";

let player: FieldPlayer | null = null;
let canvas: FieldCanvas | null = null;
let frames = 0;
let reduced = false;
let hidden = false;

const raf = (callback: FrameRequestCallback): number => {
  const scope = self as unknown as {
    requestAnimationFrame?: (cb: FrameRequestCallback) => number;
    cancelAnimationFrame?: (handle: number) => void;
  };
  if (scope.requestAnimationFrame) return scope.requestAnimationFrame(callback);
  return setTimeout(() => callback(performance.now()), 16) as unknown as number;
};

const caf = (handle: number) => {
  const scope = self as unknown as {
    requestAnimationFrame?: (cb: FrameRequestCallback) => number;
    cancelAnimationFrame?: (handle: number) => void;
  };
  if (scope.cancelAnimationFrame) scope.cancelAnimationFrame(handle);
  else clearTimeout(handle as unknown as ReturnType<typeof setTimeout>);
};

const host: FieldHost = {
  requestFrame: (callback) => raf((ms) => callback(ms)),
  cancelFrame: (handle) => caf(handle),
  reducedMotion: () => reduced,
  hidden: () => hidden,
};

self.onmessage = (event: MessageEvent<SurfaceMessage>) => {
  const message = event.data;
  switch (message.type) {
    case "init": {
      canvas = new FieldCanvas(message.canvas, { ink: message.ink });
      player = new FieldPlayer(host, { state: "inkling-drift", expression: "neutre" });
      player.attach({ draw: (frame) => (frames++, canvas?.draw(frame)) }, { eyesOnly: false });
      break;
    }
    case "size":
      canvas?.resize(message.width, message.height);
      break;
    case "pose":
      player?.setPose(message.pose);
      break;
    case "look":
      player?.setLook(message.look);
      break;
    case "wake":
      player?.wake();
      break;
    case "visible":
      player?.attachVisible?.(message.value);
      break;
    case "live":
      player?.setLive(message.value);
      break;
    case "flags":
      reduced = message.reduced;
      hidden = message.hidden;
      player?.refreshNow();
      break;
    case "speed":
      player?.setSpeed(message.value);
      break;
    case "ink":
      break;
    case "stats":
      // oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker port has no origin
      self.postMessage({ type: "stats", frames });
      frames = 0;
      break;
    case "data":
      player?.setData(message.states, message.faces);
      break;
  }
};

export type { SurfaceMessage };
