/// <reference lib="webworker" />

import type { MascotWorkerInbound } from "inkling-library-core/mascot-worker";

export type MascotWorkerMessage =
  | MascotWorkerInbound
  | { type: "resize"; width: number; height: number; dpr?: number };

export interface FrameScheduler {
  requestAnimationFrame: (callback: (now: number) => void) => number;
  cancelAnimationFrame: (id: number) => void;
}

const SAMPLES = 64;
const BASE_R = 34;
const TWO_PI = Math.PI * 2;
const EYE_SIDES = [-1, 1] as const;

// Precompute static per-sample unit-circle and harmonic angle tables once at module load.
const COS_A = new Float64Array(SAMPLES);
const SIN_A = new Float64Array(SAMPLES);
const ANGLE_3 = new Float64Array(SAMPLES);
const ANGLE_5 = new Float64Array(SAMPLES);
for (let i = 0; i < SAMPLES; i++) {
  const a = (i / SAMPLES) * TWO_PI;
  COS_A[i] = Math.cos(a);
  SIN_A[i] = Math.sin(a);
  ANGLE_3[i] = a * 3;
  ANGLE_5[i] = a * 5;
}

const DEFAULT_SCHEDULER: FrameScheduler = {
  requestAnimationFrame: (cb) =>
    typeof self !== "undefined" && typeof self.requestAnimationFrame === "function"
      ? self.requestAnimationFrame(cb)
      : (setTimeout(() => cb(Date.now()), 16) as unknown as number),
  cancelAnimationFrame: (id) => {
    if (typeof self !== "undefined" && typeof self.cancelAnimationFrame === "function") {
      self.cancelAnimationFrame(id);
    } else {
      clearTimeout(id);
    }
  },
};

export function createMascotWorkerHandler(scheduler: FrameScheduler = DEFAULT_SCHEDULER) {
  let canvas: OffscreenCanvas | null = null;
  let ctx: OffscreenCanvasRenderingContext2D | null = null;
  let dpr = 1;
  let hidden = false;
  let busy = false;
  let reducedMotion = false;
  let lookYaw = 0;
  let lookPitch = 0;
  let lookMix = 0;
  let time = 0;
  let rafId: number | null = null;
  let last = 0;

  function cancelLoop() {
    if (rafId !== null) {
      scheduler.cancelAnimationFrame(rafId);
      rafId = null;
    }
  }

  function drawFrame(dt: number) {
    if (
      !ctx ||
      !canvas ||
      canvas.width <= 0 ||
      canvas.height <= 0 ||
      !Number.isFinite(dpr) ||
      dpr <= 0
    ) {
      return;
    }
    time += Math.max(0, Math.min(dt, 0.05));
    const w = canvas.width;
    const h = canvas.height;
    ctx.clearRect(0, 0, w, h);

    ctx.save();
    ctx.scale(dpr, dpr);
    const invTwoDpr = 1 / (2 * dpr);
    const cx = w * invTwoDpr;
    const cy = h * invTwoDpr;
    const wobble = reducedMotion ? 0.015 : 0.038;
    const halfWobble = wobble * 0.5;
    const phase3 = time * 2.1;
    const phase5 = time * 1.7;

    ctx.beginPath();
    for (let i = 0; i < SAMPLES; i++) {
      const r =
        BASE_R *
        (1 + wobble * Math.sin(ANGLE_3[i]! + phase3) + halfWobble * Math.cos(ANGLE_5[i]! - phase5));
      const px = cx + COS_A[i]! * r;
      const py = cy + SIN_A[i]! * r;
      if (i === 0) ctx.moveTo(px, py);
      else ctx.lineTo(px, py);
    }
    ctx.closePath();
    ctx.fillStyle = "#1c1917";
    ctx.fill();

    const gx = lookYaw * lookMix * 9.5 + Math.sin(time * 0.7) * (1 - lookMix) * 2;
    const gy = lookPitch * lookMix * 6.5;
    ctx.fillStyle = "#fafaf9";
    for (let i = 0; i < EYE_SIDES.length; i++) {
      const side = EYE_SIDES[i]!;
      ctx.beginPath();
      ctx.ellipse(cx + gx + side * 10.5, cy + gy - 2, 2.8, 4.2, 0, 0, TWO_PI);
      ctx.fill();
    }

    if (busy) {
      ctx.beginPath();
      ctx.arc(cx + BASE_R * 0.76, cy - BASE_R * 0.76, 6.5, 0, TWO_PI);
      ctx.fillStyle = "#c86d3b";
      ctx.fill();
    }
    ctx.restore();
  }

  function loop(now: number) {
    if (hidden || !ctx || !canvas) {
      rafId = null;
      return;
    }
    const dt = last ? (now - last) / 1000 : 0.016;
    last = now;
    drawFrame(dt);
    rafId = scheduler.requestAnimationFrame(loop);
  }

  function ensureRunning() {
    if (!hidden && ctx && canvas && rafId === null) {
      last = 0;
      rafId = scheduler.requestAnimationFrame(loop);
    }
  }

  function handleMessage(msg: MascotWorkerMessage | null | undefined) {
    if (!msg || typeof msg !== "object") return;
    switch (msg.type) {
      case "init": {
        cancelLoop();
        hidden = false;
        last = 0;
        if (!msg.canvas || typeof msg.canvas.getContext !== "function") {
          canvas = null;
          ctx = null;
          return;
        }
        const nextCtx = msg.canvas.getContext("2d");
        if (!nextCtx) {
          canvas = null;
          ctx = null;
          return;
        }
        canvas = msg.canvas;
        ctx = nextCtx;
        dpr = Number.isFinite(msg.dpr) && msg.dpr > 0 ? msg.dpr : 1;
        ensureRunning();
        break;
      }
      case "resize": {
        if (!canvas || !ctx) return;
        if (Number.isFinite(msg.width) && msg.width > 0) canvas.width = Math.round(msg.width);
        if (Number.isFinite(msg.height) && msg.height > 0) canvas.height = Math.round(msg.height);
        if (msg.dpr !== undefined && Number.isFinite(msg.dpr) && msg.dpr > 0) dpr = msg.dpr;
        break;
      }
      case "pose":
        busy = Boolean(msg.busy);
        reducedMotion = Boolean(msg.reducedMotion);
        break;
      case "look":
        lookYaw = Number.isFinite(msg.yaw) ? msg.yaw : 0;
        lookPitch = Number.isFinite(msg.pitch) ? msg.pitch : 0;
        lookMix = Number.isFinite(msg.mix) ? msg.mix : 0;
        break;
      case "visibility":
        hidden = Boolean(msg.hidden);
        if (hidden) {
          cancelLoop();
        } else {
          ensureRunning();
        }
        break;
      case "dispose":
        hidden = true;
        cancelLoop();
        last = 0;
        ctx = null;
        canvas = null;
        break;
    }
  }

  return {
    handleMessage,
    isRunning: () => rafId !== null,
    isInitialized: () => canvas !== null && ctx !== null,
  };
}

const workerHandler = createMascotWorkerHandler();

if (typeof self !== "undefined") {
  self.onmessage = (event: MessageEvent<MascotWorkerMessage>) => {
    workerHandler.handleMessage(event.data);
  };
}
