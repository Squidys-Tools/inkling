import { describe, expect, test } from "bun:test";
import { FigureEngine, type Frame } from "./figure/engine";
import { EXPRESSION_BY_ID } from "./figure/model";
import { skipEyesFrames, skipStillFrames } from "./draw.ts";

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

describe("skipEyesFrames", () => {
  // A clock the test moves by hand, so the budget is the only thing under test.
  const hands = () => {
    let ms = 0;
    let count = 0;
    const paint = skipEyesFrames(
      () => count++,
      44,
      2,
      () => ms,
    );
    return {
      at: (time: number, frame: Frame) => {
        ms = time;
        paint(frame);
      },
      count: () => count,
    };
  };

  test("paints the first frame, then at most ten a second", () => {
    const engine = new FigureEngine("inkling-drift", EXPRESSION_BY_ID.get("neutre") ?? null);
    const eyes = hands();
    for (let i = 0; i <= 300; i++) eyes.at((i / 60) * 1000, engine.sample(i / 60));
    // Five seconds of drift on a 22 px canvas: about four paints a second, never more than ten.
    expect(eyes.count()).toBeGreaterThan(10);
    expect(eyes.count()).toBeLessThanOrEqual(51);
  });

  test("skips a frame whose eyes have not moved a CSS pixel", () => {
    const frame = new FigureEngine("idle", null).sample(1);
    const eyes = hands();
    eyes.at(0, frame);
    eyes.at(200, frame);
    expect(eyes.count()).toBe(1);
    const [eye] = frame.eyes;
    const m: Frame["eyes"][number]["m"] = [1, 0, 0, 1, eye!.m[4]! + 1, eye!.m[5]!];
    const moved: Frame = { ...frame, eyes: [{ ...eye!, m }, eye!] };
    eyes.at(400, moved);
    expect(eyes.count()).toBe(2);
  });
});
