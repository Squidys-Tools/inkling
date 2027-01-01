import { describe, expect, test } from "bun:test";
import { FigureEngine, type Frame } from "./figure/engine";
import { EXPRESSION_BY_ID } from "./figure/model";
import { EYES, skipStillFrames } from "./draw.ts";

// Counts the frames a canvas of `css` pixels repaints over `seconds` of drift at 60 fps.
function paints(css: number, ratio: number, seconds = 20) {
  const engine = new FigureEngine("inkling-drift", EXPRESSION_BY_ID.get("neutre") ?? null);
  let count = 0;
  const paint = skipStillFrames(() => count++, Math.round(css * ratio), ratio);
  for (let i = 0; i <= seconds * 60; i++) paint(engine.sample(i / 60));
  return count;
}

describe("skipStillFrames", () => {
  test("paints the first frame and skips the same frame again", () => {
    const frame = new FigureEngine("idle", null).sample(1);
    const drawn: Frame[] = [];
    const paint = skipStillFrames((f) => drawn.push(f), 60, 2);
    paint(frame);
    paint(frame);
    expect(drawn).toEqual([frame]);
  });

  test("paints when the eyes or the dot come or go, however little moves", () => {
    const frame = new FigureEngine("idle", null).sample(1);
    let count = 0;
    const paint = skipStillFrames(() => count++, 60, 2);
    paint(frame);
    paint({ ...frame, eyes: [] });
    paint({ ...frame, eyes: [], notif: { x: 0, y: 0, r: 1 } });
    expect(count).toBe(3);
  });

  test("a small drifting figure repaints a few times a second, not every frame", () => {
    const count = paints(30, 2);
    expect(count).toBeGreaterThan(20);
    expect(count).toBeLessThan(20 * 60 * 0.2);
  });

  test("waits half a CSS pixel, but never more than one device pixel", () => {
    // Half a CSS pixel is one device pixel at 2x, so 1x and 2x wait for the same movement.
    expect(paints(30, 1)).toBe(paints(30, 2));
    // At 3x one device pixel is less than half a CSS pixel.
    expect(paints(30, 3)).toBeGreaterThan(paints(30, 2));
  });
});

describe("skipStillFrames on the search field's eyes", () => {
  const frame = new FigureEngine("inkling-drift", null).sample(1);
  // The same eyes carried `dx` across and `dy` down the figure.
  const moved = (dx: number, dy: number): Frame => ({
    ...frame,
    eyes: frame.eyes.map((eye) => {
      const [a, b, c, d, x, y] = eye.m;
      const { left, right, top, bottom } = eye.bounds;
      return {
        ...eye,
        m: [a, b, c, d, x + dx, y + dy],
        bounds: { left: left + dx, right: right + dx, top: top + dy, bottom: bottom + dy },
      };
    }),
  });

  test("skips motion the crop follows, which moves nothing on screen", () => {
    let count = 0;
    const paint = skipStillFrames(() => count++, 44, 2, EYES);
    paint(frame);
    paint(moved(30, -20));
    expect(count).toBe(1);
  });

  test("repaints a few times a second while drifting, blinks included", () => {
    const engine = new FigureEngine("inkling-drift", EXPRESSION_BY_ID.get("neutre") ?? null);
    let count = 0;
    const paint = skipStillFrames(() => count++, 44, 2, EYES);
    for (let i = 0; i <= 20 * 60; i++) paint(engine.sample(i / 60));
    expect(count).toBeGreaterThan(20);
    expect(count).toBeLessThan(20 * 10);
  });
});
