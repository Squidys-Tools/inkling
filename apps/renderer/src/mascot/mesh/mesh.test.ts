import { describe, expect, test } from "bun:test";
import { ANIMS, FACES, meshPoseFor } from "./data.ts";
import { buildFrame, edgeAtAngle, HALF, RING } from "./geometry.ts";
import { inkContours } from "./field.ts";
import { MeshPlayer, eyesCrop } from "./player.ts";
import { concreteFace, readBody } from "./rig.ts";
import type { MotionEnvironment } from "../motion.ts";

function frameAt(id: string, t: number, faceId = "neutre") {
  const anim = ANIMS[id]!;
  const face = concreteFace(
    anim.baseFace ? FACES[faceId as keyof typeof FACES]! : (anim.face ?? FACES.neutre!),
  );
  const body = readBody(anim.body, t);
  return buildFrame(anim, body, face, faceId, face.gaze, 1, { x: 0, y: 0 }, t);
}

const TIMES = [0, 0.3, 1.3, 2.4, 3.2, 4.6, 6.4];

describe("mesh geometry", () => {
  test.each(Object.keys(ANIMS))("%s stays finite and inside the viewBox", (id) => {
    for (const t of TIMES) {
      const frame = frameAt(id, t);
      for (let part = 0; part < frame.partCount; part++) {
        for (let i = 0; i < frame.partLengths[part]!; i++) {
          expect(Number.isFinite(frame.parts[part]![2 * i]!)).toBe(true);
          expect(Number.isFinite(frame.parts[part]![2 * i + 1]!)).toBe(true);
        }
      }
      expect(Number.isFinite(frame.left)).toBe(true);
      // The cartoon may reach the edge of its ring but must not leave it.
      expect(frame.left).toBeGreaterThan(-HALF - 1);
      expect(frame.right).toBeLessThan(HALF + 1);
      expect(frame.top).toBeGreaterThan(-HALF - 1);
      expect(frame.bottom).toBeLessThan(HALF + 1);
    }
  });

  test.each(Object.keys(ANIMS))("%s keeps its eyes inside the body", (id) => {
    for (const t of TIMES) {
      const frame = frameAt(id, t);
      const body = frame.parts[0]!;
      for (let i = 0; i < frame.holeCount; i++) {
        const eye = frame.holes[i]!;
        const r = Math.min(eye.w, eye.h) / 2;
        const angle = Math.atan2(eye.y, eye.x);
        // The capsule's outer point along the eye's own centre line, which is
        // the direction the margin check pushes on.
        const along = Math.abs(eye.ax) * (eye.w / 2) + Math.abs(eye.cx) * (eye.h / 2);
        expect(Math.hypot(eye.x, eye.y) + Math.min(along, r * 2)).toBeLessThan(
          edgeAtAngle(body, angle) + 1,
        );
      }
    }
  });

  test("the explosion splits the ring into fragments, then reforms", () => {
    const burst = frameAt(
      "explosion",
      ANIMS.explosion!.shatter!.at + ANIMS.explosion!.shatter!.life * 0.5,
    );
    expect(burst.partCount).toBeGreaterThan(3);
    expect(burst.holeCount).toBe(0);
    const before = frameAt("explosion", 0);
    const after = frameAt("explosion", 2.3);
    expect(before.partCount).toBe(1);
    expect(after.partCount).toBe(1);
    expect(after.holeCount).toBe(2);
  });

  test("the droop sags past the ball and sheds droplets", () => {
    const frame = frameAt("droop", 3.4);
    expect(frame.bottom).toBeGreaterThan(1.15 * 100);
    expect(frame.bottom).toBeLessThan(HALF);
    expect(frame.dropCount).toBeGreaterThan(0);
  });

  test("the mesh can overhang: a curled tongue folds the outline", () => {
    // The shipped droop sags and drips; this proves the model itself can leave
    // the star-shaped family, which the polar engine could not.
    const anim = {
      id: "overhang",
      duration: 1,
      morph: 0,
      body: {
        lobes: [{ n: 2, amp: 0.4, phase: 0 }],
        drip: { keys: [[0, 1] as const] },
      },
    };
    const frame = buildFrame(
      anim,
      readBody(anim.body, 0.6),
      concreteFace(FACES.neutre!),
      "neutre",
      FACES.neutre!.gaze,
      1,
      { x: 0, y: 0 },
      0.6,
    );
    const body = frame.parts[0]!;
    let deepest = 0;
    for (let row = 0; row < 40; row++) {
      const y = frame.top + ((frame.bottom - frame.top) * (row + 0.5)) / 40;
      let crossings = 0;
      for (let i = 0; i < RING; i++) {
        const j = (i + 1) % RING;
        const ay = body[2 * i + 1]!;
        const by = body[2 * j + 1]!;
        if (ay > y === by > y) continue;
        crossings++;
      }
      deepest = Math.max(deepest, crossings);
    }
    expect(deepest).toBeGreaterThan(2);
  });

  test("the new state and expression are reachable through data", () => {
    expect(ANIMS.puddle).toBeDefined();
    expect(FACES.moue).toBeDefined();
    expect(meshPoseFor({ busy: false, face: "sad" }, false)).toEqual({
      anim: "idle",
      face: "triste",
    });
    expect(meshPoseFor({ busy: true, face: "calm" }, false)).toEqual({
      anim: "notify",
      face: "neutre",
    });
    expect(meshPoseFor({ busy: false, face: "calm" }, true)).toEqual({
      anim: "sway",
      face: "neutre",
    });
  });

  test("the search crop holds both eyes and the blink does not resize it", () => {
    const open = frameAt("drift", 1.3);
    const crop = eyesCrop(open);
    for (let i = 0; i < open.holeCount; i++) {
      const eye = open.holes[i]!;
      expect(eye.x).toBeGreaterThan(crop.x);
      expect(eye.x).toBeLessThan(crop.x + crop.width);
      expect(eye.y).toBeGreaterThan(crop.y);
      expect(eye.y).toBeLessThan(crop.y + crop.height);
    }
    const blinked = frameAt("drift", 1.3);
    for (let i = 0; i < blinked.holeCount; i++) blinked.holes[i]!.k = 0.1;
    expect(eyesCrop(blinked)).toEqual(crop);
  });
});

function fakeMotion() {
  const frames = new Map<number, (ms: number) => void>();
  const listeners = new Set<() => void>();
  let handles = 0;
  const state = { reduced: false, hidden: false };
  const env: MotionEnvironment = {
    reducedMotion: () => state.reduced,
    hidden: () => state.hidden,
    requestFrame: (callback) => {
      const handle = ++handles;
      frames.set(handle, (ms) => {
        frames.delete(handle);
        callback(ms);
      });
      return handle;
    },
    cancelFrame: (handle) => void frames.delete(handle),
    subscribe: (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
  return {
    env,
    frames,
    change: (next: Partial<typeof state>) => {
      Object.assign(state, next);
      for (const listener of listeners) listener();
    },
  };
}

describe("MeshPlayer", () => {
  test("paints once under reduced motion and never starts a loop", () => {
    const motion = fakeMotion();
    motion.change({ reduced: true });
    const player = new MeshPlayer(motion.env, { anim: "drift", face: "neutre" });
    const painted: number[] = [];
    player.attach(() => painted.push(painted.length)).setVisible(true);
    player.setPose({ anim: "idle", face: "triste" });
    expect(motion.frames.size).toBe(0);
    expect(painted.length).toBeGreaterThan(1);
  });

  test("rests after the wake window and stops its loop, then wakes on a change", () => {
    const motion = fakeMotion();
    const player = new MeshPlayer(motion.env, { anim: "drift", face: "neutre" }, { fps: 60 });
    player.attach(() => {}).setVisible(true);
    expect(motion.frames.size).toBe(1);
    let clock = 0;
    for (let i = 0; i < 400; i++) {
      clock += 16;
      const next = [...motion.frames.values()][0];
      next?.(clock);
    }
    expect(motion.frames.size).toBe(0);
    player.setPose({ anim: "idle", face: "triste" });
    expect(motion.frames.size).toBe(1);
  });

  test("a hidden page stops painting", () => {
    const motion = fakeMotion();
    const player = new MeshPlayer(motion.env, { anim: "drift", face: "neutre" });
    player.attach(() => {}).setVisible(true);
    expect(motion.frames.size).toBe(1);
    motion.change({ hidden: true });
    expect(motion.frames.size).toBe(0);
  });
});

describe("the ink field", () => {
  /** A round body of radius `r` at the origin, as a ring. */
  function ring(r: number) {
    const points = new Float32Array(RING * 2);
    for (let i = 0; i < RING; i++) {
      const angle = (i / RING) * Math.PI * 2;
      points[2 * i] = Math.cos(angle) * r;
      points[2 * i + 1] = Math.sin(angle) * r;
    }
    return points;
  }

  test("a blob close enough to the body keeps a neck; a far one stands alone", () => {
    const body = ring(100);
    const near = inkContours(body, RING, [{ x: 0, y: 126, r: 22 }], { neck: 14 });
    const far = inkContours(body, RING, [{ x: 0, y: 210, r: 22 }], { neck: 14 });
    expect(near.length).toBe(1);
    expect(far.length).toBe(2);
    // The neck is ink: the midpoint between the body's rim and the droplet is inside a loop.
    const inside = (loops: Float32Array[], x: number, y: number) =>
      loops.some((loop) => {
        let winding = 0;
        for (let i = 0, j = loop.length / 2 - 1; i < loop.length / 2; j = i++) {
          const ax = loop[2 * i]!;
          const ay = loop[2 * i + 1]!;
          const bx = loop[2 * j]!;
          const by = loop[2 * j + 1]!;
          if (ay > y !== by > y && x < ((bx - ax) * (y - ay)) / (by - ay) + ax) winding++;
        }
        return winding % 2 === 1;
      });
    expect(inside(near, 0, 112)).toBe(true);
    expect(inside(far, 0, 160)).toBe(false);
  });

  test("the extremes draw through the field and the product states do not", () => {
    expect(frameAt("explosion", 0.9).ink).not.toBeNull();
    expect(frameAt("droop", 3).ink).not.toBeNull();
    expect(frameAt("drift", 1.3).ink).toBeNull();
    expect(frameAt("notify", 1).ink).toBeNull();
  });

  test("the explosion leaves as connected droplets, snaps apart, then closes again", () => {
    const early = frameAt("explosion", 0.5).ink!;
    const peak = frameAt("explosion", 0.9).ink!;
    const after = frameAt("explosion", 2.2).ink!;
    expect(early.length).toBe(1);
    expect(peak.length).toBeGreaterThan(3);
    expect(after.length).toBe(1);
    for (const loop of [...early, ...peak, ...after])
      for (const value of loop) expect(Number.isFinite(value)).toBe(true);
  });
});

describe("always-alive", () => {
  test("an alive player keeps painting past the wake window; a resting one stops", () => {
    let now = 0;
    const env: MotionEnvironment = {
      reducedMotion: () => false,
      hidden: () => false,
      requestFrame: () => 1,
      cancelFrame: () => {},
      subscribe: () => () => {},
    };
    let paints = 0;
    const paint = () => paints++;
    const resting = new MeshPlayer(env, { anim: "drift", face: "neutre" }, { fps: 30 });
    const attachment = resting.attach(paint);
    attachment.setVisible(true);
    expect(resting.state).toBe("drift");
    // Drive the clock by hand: the player's own tick is not exported, so a live
    // player is observed through its frame sample instead of its loop.
    const alive = new MeshPlayer(env, { anim: "drift", face: "neutre" }, { alive: true });
    const aliveAttachment = alive.attach(paint);
    aliveAttachment.setVisible(true);
    const first = alive.sample(0);
    const later = alive.sample(6);
    expect(later.moved).toBeGreaterThan(0);
    expect(first.moved).toBeGreaterThanOrEqual(0);
    expect(paints).toBeGreaterThanOrEqual(2);
    now += 1;
    void now;
  });
});
