import { describe, expect, test } from "bun:test";
import { FigureEngine } from "./engine";
import { inkContours } from "./field";
import { SAMPLES, TAU } from "./model";
import { STATE_BY_ID, type StateId } from "./states";

const ring = (radius = 100) =>
  Float64Array.from(
    { length: SAMPLES * 2 },
    (_, i) => (i % 2 === 0 ? Math.cos : Math.sin)(((i / 2) | 0) * (TAU / SAMPLES)) * radius,
  );

/** Twice the signed area, so a loop's size is comparable without a shape. */
function area(loop: Float32Array) {
  let sum = 0;
  const n = loop.length / 2;
  for (let i = 0; i < n; i++) {
    const j = (i + 1) % n;
    sum += loop[2 * i]! * loop[2 * j + 1]! - loop[2 * j]! * loop[2 * i + 1]!;
  }
  return Math.abs(sum) / 2;
}

describe("inkContours", () => {
  test("traces a bare ring as one loop of its size", () => {
    const [loop, ...rest] = inkContours(ring(), SAMPLES, [], { neck: 7 });
    expect(rest).toHaveLength(0);
    // Filled a neck's half outside the ring, so the loop is slightly larger.
    const flat = Math.PI * 100 * 100;
    expect(area(loop!)).toBeGreaterThan(flat);
    expect(area(loop!)).toBeLessThan(flat * 1.1);
  });

  test("a blob at the rim joins the body, a blob far out is its own loop", () => {
    const near = inkContours(ring(), SAMPLES, [{ x: 104, y: 0, r: 10 }], { neck: 7 });
    expect(near).toHaveLength(1);
    expect(area(near[0]!)).toBeGreaterThan(Math.PI * 100 * 100);
    const far = inkContours(ring(), SAMPLES, [{ x: 220, y: 0, r: 14 }], { neck: 7 });
    expect(far).toHaveLength(2);
  });
});

describe("the ink extremes", () => {
  const extremes: StateId[] = ["inkling-explosion", "inkling-droop"];

  test("trace ink loops at their peak", () => {
    for (const state of extremes) {
      const engine = new FigureEngine(state, null);
      const frame = engine.sample(STATE_BY_ID.get(state)!.morph + 0.6);
      expect(frame.ink?.length ?? 0).toBeGreaterThan(0);
    }
  });

  test("the explosion pulls apart and comes back whole", () => {
    const engine = new FigureEngine("inkling-explosion", null);
    expect(engine.sample(1.1).ink!.length).toBeGreaterThan(10);
    expect(engine.sample(2.3).ink).toHaveLength(1);
  });
});
