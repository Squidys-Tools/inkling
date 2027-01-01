import { describe, expect, test } from "bun:test";
import { FigureEngine, type Frame } from "./figure/engine";
import { COS, EXPRESSION_BY_ID, R, SAMPLES, SIN, SPLASH } from "./figure/model";
import type { StateId } from "./figure/states";

function eyeSpread(frame: Frame): number {
  const [a, b] = frame.eyes.map((e) => ({ x: e.m[4], y: e.m[5] }));
  return Math.hypot(a!.x - b!.x, a!.y - b!.y);
}

describe("inkling alive states", () => {
  test("drift ripples for 12 s without NaN and holds eye spacing", () => {
    const engine = new FigureEngine("inkling-drift", EXPRESSION_BY_ID.get("neutre") ?? null);
    const frames = [0, 2, 4, 6, 8, 10, 12].map((t) => engine.sample(t));
    for (const frame of frames) {
      expect(frame.body.every(Number.isFinite)).toBe(true);
      expect(frame.eyes.length).toBe(2);
      // Peak-normalized silhouette: constant visual weight at any instant.
      for (const n of frame.body) expect(Math.abs(n)).toBeLessThan(120);
    }
    expect(new Set(frames.map((f) => f.body.join())).size).toBeGreaterThan(1);
    // The body ripples in place, as in PR 670, rather than turning as a whole:
    // the outline's first point stays on the +x axis, give or take the float.
    for (const frame of frames) expect(Math.abs(frame.body[1]!)).toBeLessThan(1);
    // steadyFace: lobes moving underneath must not pump the gaze apart.
    // Natural drift wobble accounts for a few units; the old fit swung ~10+.
    const spreads = frames.map(eyeSpread);
    expect(Math.min(...spreads)).toBeGreaterThan(10);
    expect(Math.max(...spreads) - Math.min(...spreads)).toBeLessThan(8);
  });

  test("splash faces keep breathing room around the eyes", () => {
    // Conservative blanket eye radius (tracks EYE_H x R / 2): real margins
    // read higher. Catches a removed splash bonus or a reverted drift face.
    const contour = Array.from({ length: SAMPLES }, (_, i) => ({
      x: SPLASH[i]! * R * COS[i]!,
      y: SPLASH[i]! * R * SIN[i]!,
    }));
    const margin = (state: StateId, t: number): number => {
      const frame = new FigureEngine(state, EXPRESSION_BY_ID.get("neutre") ?? null).sample(t);
      let m = Infinity;
      for (const eye of frame.eyes)
        for (const q of contour) {
          const d = Math.hypot(q.x - eye.m[4], q.y - eye.m[5]) - 25;
          if (d < m) m = d;
        }
      return m;
    };
    expect(margin("idle", 1.0)).toBeGreaterThan(2);
    expect(margin("inkling-sway", 1.0)).toBeGreaterThan(2);
    expect(margin("inkling-drift", 4.0)).toBeGreaterThan(0);
  });
});
