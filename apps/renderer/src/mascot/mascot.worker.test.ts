import { describe, expect, test } from "bun:test";
import { createMascotWorkerHandler, type FrameScheduler } from "./mascot.worker.ts";

function fakeScheduler() {
  let nextId = 1;
  const active = new Map<number, (now: number) => void>();
  const scheduler: FrameScheduler = {
    requestAnimationFrame(cb) {
      const id = nextId++;
      active.set(id, cb);
      return id;
    },
    cancelAnimationFrame(id) {
      active.delete(id);
    },
  };
  return { scheduler, active };
}

function fakeCanvas(withContext = true): OffscreenCanvas {
  const noop = () => {};
  const ctx = {
    clearRect: noop,
    save: noop,
    scale: noop,
    beginPath: noop,
    moveTo: noop,
    lineTo: noop,
    closePath: noop,
    fill: noop,
    ellipse: noop,
    arc: noop,
    restore: noop,
    fillStyle: "",
  };
  return {
    width: 120,
    height: 120,
    getContext: () => (withContext ? ctx : null),
  } as unknown as OffscreenCanvas;
}

describe("mascot.worker lifecycle", () => {
  test("ignores resize and visibility messages when canvas is uninitialized", () => {
    const { scheduler, active } = fakeScheduler();
    const handler = createMascotWorkerHandler(scheduler);

    expect(() => handler.handleMessage({ type: "resize", width: 200, height: 200, dpr: 2 })).not.toThrow();
    expect(() => handler.handleMessage({ type: "visibility", hidden: false })).not.toThrow();
    expect(() => handler.handleMessage({ type: "visibility", hidden: true })).not.toThrow();
    expect(handler.isInitialized()).toBe(false);
    expect(active.size).toBe(0);
  });

  test("handles missing OffscreenCanvas context without throwing", () => {
    const { scheduler, active } = fakeScheduler();
    const handler = createMascotWorkerHandler(scheduler);

    expect(() =>
      handler.handleMessage({ type: "init", canvas: fakeCanvas(false), dpr: 2 }),
    ).not.toThrow();
    expect(handler.isInitialized()).toBe(false);
    expect(active.size).toBe(0);
  });

  test("recovers cleanly across StrictMode init -> dispose -> init without leaking frames", () => {
    const { scheduler, active } = fakeScheduler();
    const handler = createMascotWorkerHandler(scheduler);

    const canvas1 = fakeCanvas(true);
    handler.handleMessage({ type: "init", canvas: canvas1, dpr: 2 });
    expect(handler.isInitialized()).toBe(true);
    expect(handler.isRunning()).toBe(true);
    expect(active.size).toBe(1);

    handler.handleMessage({ type: "dispose" });
    expect(handler.isInitialized()).toBe(false);
    expect(handler.isRunning()).toBe(false);
    expect(active.size).toBe(0);

    const canvas2 = fakeCanvas(true);
    handler.handleMessage({ type: "init", canvas: canvas2, dpr: 0 });
    expect(handler.isInitialized()).toBe(true);
    expect(handler.isRunning()).toBe(true);
    expect(active.size).toBe(1);

    handler.handleMessage({ type: "resize", width: 240, height: 180, dpr: 2 });
    expect(canvas2.width).toBe(240);
    expect(canvas2.height).toBe(180);

    handler.handleMessage({ type: "visibility", hidden: true });
    expect(active.size).toBe(0);
    handler.handleMessage({ type: "visibility", hidden: false });
    expect(active.size).toBe(1);
  });
});
