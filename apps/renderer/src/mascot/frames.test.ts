import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { faceOffsetSource } from "../../../../tools/mascot/face-offsets";
import { FigureEngine, type Frame } from "./figure/engine";
import { EXPRESSION_BY_ID, EXPRESSIONS } from "./figure/model";
import type { StateId } from "./figure/states";

// The mascot's motion is measured, not designed here: these frames pin it, so a
// refactor of the engine or the states must reproduce them to the pixel.

const neutre = EXPRESSION_BY_ID.get("neutre")!;

/** The outline's first point, then each eye's centre, then the notification dot's. */
const points = (frame: Frame) => [
  frame.body[0]!,
  frame.body[1]!,
  ...frame.eyes.flatMap((eye) => [eye.m[4], eye.m[5]]),
  ...(frame.notif ? [frame.notif.x, frame.notif.y] : []),
];

function expectFrame(frame: Frame, expected: number[]) {
  const actual = points(frame);
  expect(actual).toHaveLength(expected.length);
  for (const [i, value] of expected.entries()) expect(actual[i]!).toBeCloseTo(value, 1);
}

const AT_1_3: Array<[StateId, number[]]> = [
  ["idle", [97.32, 0.27, 14.06, -30.91, 49.66, -36.61]],
  ["notify", [97.32, 0.27, -24.2, -4.48, 26.21, -16.5, 66.77, -59.81]],
  ["inkling-sway", [96.85, 9.85, 14.78, -32.39, 49.55, -36.51]],
  ["inkling-drift", [95.63, 34.22, 7.92, -45.52, 40.69, -52.8]],
  ["inkling-drift-faced", [95.63, 34.22, 18.12, -40.47, 59.9, -51.12]],
];

const STATES: StateId[] = AT_1_3.map(([state]) => state);

/** Pinned from the vendored engine this one replaced: idle, to drift, to notify while frowning. */
const MID_MORPH = [97.71, 0.46, -18.26, -10.67, 32.41, -22.65, 67.53, -60.42];

describe("mascot frames", () => {
  test.each(AT_1_3)("%s on the splash body", (state, expected) => {
    expectFrame(new FigureEngine(state, neutre).sample(1.3), expected);
  });

  test("a change mid-morph blends from the frame on screen", () => {
    const engine = new FigureEngine("idle", neutre);
    engine.setState("inkling-drift", 0.5);
    engine.setState("notify", 0.6);
    engine.setExpression(EXPRESSION_BY_ID.get("colere")!, 0.6);
    expectFrame(engine.sample(0.75), MID_MORPH);
  });

  test("the stored face offsets match the eye fit they were solved from", () => {
    const stored = readFileSync(new URL("./figure/faceOffsets.ts", import.meta.url), "utf8");
    expect(stored).toBe(faceOffsetSource());
  });

  test("eyes are always fully opaque, so one even-odd fill can paint them", () => {
    for (const state of STATES)
      for (const face of EXPRESSIONS) {
        const engine = new FigureEngine(state, face);
        engine.setLook({ yaw: 30, pitch: -30, mix: 1, wander: 0.35 }, 0);
        for (let t = 0; t < 6; t += 0.37)
          for (const eye of engine.sample(t).eyes) expect(eye.alpha).toBe(1);
      }
  });
});
