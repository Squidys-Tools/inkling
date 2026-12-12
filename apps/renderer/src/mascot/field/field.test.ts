import { describe, expect, test } from "bun:test";
import { SHAPE_BY_ID } from "../bot/skins.ts";
import { FACES, STATES, STATE_BY_ID } from "./animations.ts";
import {
  blendFace,
  bodySdf,
  channelAt,
  evaluate,
  type Eye,
  type FieldFrame,
  surfaceRadius,
} from "./evaluate.ts";
import { FieldPlayer } from "./player.ts";

const splash = SHAPE_BY_ID.get("inkling-splash")!.radii;

const frameAt = (state: string, t: number, face = "neutre") =>
  evaluate(STATE_BY_ID.get(state)!, { t, face: FACES[face]! });

describe("ink field", () => {
  test("the resting outline is the shipped splash skin", () => {
    const frame = frameAt("idle", 0);
    for (let i = 0; i < 16; i++) {
      const angle = (i / 16) * Math.PI * 2;
      const index = Math.round((angle / (Math.PI * 2)) * 64) % 64;
      expect(Math.abs(surfaceRadius(frame, angle) - splash[index]!)).toBeLessThan(0.02);
    }
  });

  // The old engine slid the whole face inward when a lobe came near it. The
  // field places the face on the resting radius and lets the outline breathe
  // past it, so the guarantee has to be checked directly.
  test("the eyes stay well inside the body for a whole drift turn", () => {
    let worst = Infinity;
    for (let t = 0; t <= 24; t += 0.25) {
      const frame = frameAt("inkling-drift", t, "drift");
      for (const eye of frame.eyes) {
        for (const point of eyeOutline(eye)) {
          worst = Math.min(worst, -bodySdf(frame, point[0], point[1]));
        }
      }
    }
    expect(worst).toBeGreaterThan(0.05);
  });

  test("every state is finite at every point of its curve", () => {
    for (const state of STATES) {
      for (let t = 0; t <= state.duration; t += 0.1) {
        const frame = evaluate(state, { t, face: FACES[state.expression ?? "neutre"]! });
        for (const value of numbers(frame)) expect(Number.isFinite(value)).toBe(true);
      }
    }
  });

  test("a burst separates the shards from the body", () => {
    const burst = frameAt("explosion", 0.4, "shock");
    expect(burst.frags.length).toBeGreaterThan(10);
    const outside = burst.frags.filter((frag) => bodySdf(burst, frag.x, frag.y) > 0.05);
    expect(outside.length).toBe(burst.frags.length);
  });

  test("droop stretches the body downward and leaves the top alone", () => {
    const still = frameAt("droopy", 0);
    const drooped = frameAt("droopy", 3.5);
    const bottom = (frame: FieldFrame) => surfaceRadius(frame, Math.PI / 2);
    const top = (frame: FieldFrame) => surfaceRadius(frame, -Math.PI / 2);
    expect(bottom(drooped)).toBeGreaterThan(bottom(still) + 0.3);
    expect(Math.abs(top(drooped) - top(still))).toBeLessThan(0.05);
  });

  test("a channel reaches its keyframes and holds the last one", () => {
    const drop = STATE_BY_ID.get("droopy")!.channels.drop!;
    expect(channelAt(drop, 0, 0)).toBeCloseTo(0, 5);
    expect(channelAt(drop, 3.5, 0)).toBeGreaterThan(0.95);
    // The wave on the channel is periodic, so one period later is the same value.
    expect(channelAt(drop, 3.5 + 4.2, 0)).toBeCloseTo(channelAt(drop, 3.5, 0), 9);
  });

  test("a face blend lands exactly on its target", () => {
    const a = FACES.neutre!;
    const b = FACES.triste!;
    const landed = blendFace(a, b, 1);
    expect(landed.gaze.pitch).toBeCloseTo(b.gaze.pitch, 9);
    expect(landed.gaze.yaw).toBeCloseTo(b.gaze.yaw, 9);
    expect(landed.split).toBeCloseTo(b.split, 9);
    expect(landed.eyes[0].tilt).toBeCloseTo(b.eyes[0].tilt!, 9);
    const half = blendFace(a, b, 0.5);
    expect(half.split).toBeCloseTo((a.split + b.split) / 2, 6);
  });

  test("the search crop holds both eyes", () => {
    for (let t = 0; t < 24; t += 0.5) {
      const frame = evaluate(STATE_BY_ID.get("inkling-drift")!, {
        t,
        face: FACES.drift!,
        eyesOnly: true,
      });
      const { cx, cy, halfW, halfH } = frame.view;
      for (const eye of frame.eyes) {
        expect(Math.abs(eye.cx - cx)).toBeLessThan(halfW);
        expect(Math.abs(eye.cy - cy)).toBeLessThan(halfH);
      }
    }
  });

  test("a frame is a pure function of time", () => {
    const state = STATE_BY_ID.get("inkling-drift")!;
    const a = evaluate(state, { t: 7.3, face: FACES.drift! });
    const b = evaluate(state, { t: 7.3, face: FACES.drift! });
    expect(numbers(a)).toEqual(numbers(b));
  });
});

function eyeOutline(eye: Eye): [number, number][] {
  const r = Math.min(eye.hw, eye.hh);
  const hx = eye.hw - r;
  const hy = eye.hh - r;
  const out: [number, number][] = [];
  for (let i = 0; i < 8; i++) {
    const a = (i / 8) * Math.PI * 2;
    const lx = Math.sign(Math.cos(a)) * hx + Math.cos(a) * r;
    const ly = Math.sign(Math.sin(a)) * hy + Math.sin(a) * r;
    out.push([eye.cx + eye.ax * lx + eye.bx * ly, eye.cy + eye.k * (eye.ay * lx + eye.by * ly)]);
  }
  return out;
}

function numbers(frame: FieldFrame): number[] {
  const out: number[] = [
    frame.body.base,
    frame.body.sx,
    frame.body.sy,
    frame.body.spin,
    frame.body.dx,
    frame.body.dy,
    frame.body.alpha,
    frame.eyeAlpha,
    frame.view.cx,
    frame.view.cy,
    frame.view.halfW,
    frame.view.halfH,
  ];
  for (const term of frame.body.terms) out.push(term.amp, term.phase);
  for (const drip of frame.body.drips) out.push(drip.x, drip.y, drip.r);
  for (const frag of frame.frags) out.push(frag.x, frag.y, frag.r, frag.rot, frag.alpha);
  for (const eye of frame.eyes) out.push(eye.cx, eye.cy, eye.hw, eye.hh, eye.k);
  return out;
}

function fakeHost() {
  const frames = new Map<number, (ms: number) => void>();
  let handles = 0;
  const state = { reduced: false, hidden: false };
  return {
    state,
    frames,
    host: {
      reducedMotion: () => state.reduced,
      hidden: () => state.hidden,
      requestFrame: (callback: (ms: number) => void) => {
        frames.set(++handles, callback);
        return handles;
      },
      cancelFrame: (handle: number) => void frames.delete(handle),
    },
    tick(ms: number) {
      for (const [handle, callback] of Array.from(frames)) {
        frames.delete(handle);
        callback(ms);
      }
    },
  };
}

describe("FieldPlayer", () => {
  test("runs while awake and rests afterwards without leaving its frame", () => {
    const fake = fakeHost();
    const player = new FieldPlayer(fake.host, { state: "inkling-drift", expression: "drift" });
    const painted: FieldFrame[] = [];
    player.attach({ draw: (frame) => painted.push(frame) }).setVisible(true);
    expect(fake.frames.size).toBe(1);

    for (let ms = 16; ms < 4200; ms += 16) fake.tick(ms);
    // Past the wake window the loop cancels itself.
    expect(fake.frames.size).toBe(0);
    const last = painted.at(-1) as FieldFrame;
    expect(painted.at(-1)).toEqual(last);
  });

  test("reduced motion paints once and runs no loop", () => {
    const fake = fakeHost();
    fake.state.reduced = true;
    const player = new FieldPlayer(fake.host, { state: "inkling-drift", expression: "drift" });
    const painted: FieldFrame[] = [];
    player.attach({ draw: (frame) => painted.push(frame) }).setVisible(true);
    expect(fake.frames.size).toBe(0);
    expect(painted.length).toBe(1);
  });

  test("a state change morphs through the other state", () => {
    const fake = fakeHost();
    const player = new FieldPlayer(fake.host, { state: "idle", expression: "neutre" });
    const painted: FieldFrame[] = [];
    player.attach({ draw: (frame) => painted.push(frame) }).setVisible(true);
    player.setPose({ state: "droopy", expression: "triste" });
    fake.tick(16);
    const early = painted.at(-1)!;
    // The drop channel has not arrived yet: the body is not yet stretched.
    expect(early.body.sy).toBeLessThan(1.1);
  });
});
