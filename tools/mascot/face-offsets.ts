// Solves where the mascot's face sits on the splash body, and writes the table the app reads.
// Run `bun tools/mascot/face-offsets.ts` after changing a face, a state or the splash.
//
// The engine scales each eye's centre to the body's radius in its direction, but
// not its size, so on the lobed splash a capsule can reach the edge. Moving both
// eyes together by one offset per face keeps their spacing, size and tilt. The
// search below is bloub's eyefit (MIT, Jérémy Perret); it ran in the app, once
// per face on first use, until these few answers were written down instead.
import { writeFileSync } from "node:fs";
import { resolve } from "node:path";
import {
  COS,
  EXPRESSIONS,
  R as BALL,
  SAMPLES,
  SIN,
  SPLASH,
  eyePlaces,
  radiusAt,
  type Expression,
} from "../../apps/renderer/src/mascot/figure/model";
import { STATE_BY_ID, type Body, type Pose, type StateDef } from "../../apps/renderer/src/mascot/figure/states";

type Point = { x: number; y: number };

/** The solver's ball radius; offsets come out in units of it. */
const R = BALL;

/** The exact reach of the gaze's wander and the body's float at rest. */
const WANDER_YAW = 5.5 + 1.6;
const WANDER_PITCH = 4.2 + 1.3;
const FLOAT = Math.hypot(0.006, 0.007) * R;

/** The splash needs more room than the circle's near-graze to read as clear of the edge. */
const SPLASH_BONUS = 12;

/** Directions probed and bisection steps. */
const DIRECTIONS = 12;
const BISECTIONS = 8;

function outline(body: Body, radii: ArrayLike<number>): Point[] {
  const cr = Math.cos(body.rot);
  const sr = Math.sin(body.rot);
  return Array.from({ length: SAMPLES }, (_, i) => {
    const x = radii[i]! * COS[i]!;
    const y = radii[i]! * SIN[i]!;
    return {
      x: ((x * cr - y * sr) * body.sx + body.cx) * R,
      y: ((x * sr + y * cr) * body.sy + body.cy) * R,
    };
  });
}

type Face = Pick<Pose, "gaze" | "split" | "eyes">;

/** One open eye: a segment (centre ± half axis) thickened by a disc mapped through the tangent frame. */
interface Capsule {
  x: number;
  y: number;
  ax: number;
  ay: number;
  r: number;
  m: [number, number, number, number];
}

function capsules(face: Face, body: Body, radii: ArrayLike<number>): Capsule[] {
  const out: Capsule[] = [];
  const places = eyePlaces(face.gaze, R, face.split);
  for (let i = 0; i < 2; i++) {
    const e = places[i]!;
    if (e.depth <= 0.02) continue;
    const shape = face.eyes[i]!;
    const phi = (shape.tilt * Math.PI) / 180;
    const cp = Math.cos(phi);
    const sp = Math.sin(phi);
    const ax = e.a * cp + e.c * sp;
    const ay = e.b * cp + e.d * sp;
    const cx = -e.a * sp + e.c * cp;
    const cy = -e.b * sp + e.d * cp;
    const hw = Math.max(shape.w * R, 0.01) / 2;
    const hh = Math.max(shape.h * R, 0.01) / 2;
    const r = Math.min(hw, hh);
    const long = hh > hw;
    const half = long ? hh - r : hw - r;
    const fit = radiusAt(radii, Math.atan2(e.y, e.x) - body.rot);
    out.push({
      x: e.x * fit,
      y: e.y * fit,
      ax: (long ? cx : ax) * half,
      ay: (long ? cy : ay) * half,
      r,
      m: [ax, ay, cx, cy],
    });
  }
  return out;
}

/** The shortest gap from an outline to a segment, and the unit vector that widens it. */
function nearest(pts: Point[], x0: number, y0: number, x1: number, y1: number) {
  const sx = x1 - x0;
  const sy = y1 - y0;
  const len2 = sx * sx + sy * sy;
  let best = Infinity;
  let vx = 0;
  let vy = 0;
  for (const p of pts) {
    let t = len2 > 0 ? ((p.x - x0) * sx + (p.y - y0) * sy) / len2 : 0;
    t = t < 0 ? 0 : t > 1 ? 1 : t;
    const ex = x0 + t * sx - p.x;
    const ey = y0 + t * sy - p.y;
    const d2 = ex * ex + ey * ey;
    if (d2 < best) {
      best = d2;
      vx = ex;
      vy = ey;
    }
  }
  const d = Math.sqrt(best);
  return { d, ux: d > 1e-9 ? vx / d : 0, uy: d > 1e-9 ? vy / d : 0 };
}

interface Trial {
  capsules: Capsule[];
  reference: Capsule[];
  outline: Point[];
  referenceOutline: Point[];
}

function tightest(pts: Point[], caps: Capsule[], tx: number, ty: number) {
  let margin = Infinity;
  for (const e of caps) {
    const x = e.x + tx;
    const y = e.y + ty;
    const a = nearest(pts, x - e.ax, y - e.ay, x + e.ax, y + e.ay);
    const [m0, m1, m2, m3] = e.m;
    const reach = e.r * Math.hypot(m0 * a.ux + m1 * a.uy, m2 * a.ux + m3 * a.uy) + FLOAT;
    if (a.d - reach < margin) margin = a.d - reach;
  }
  return margin;
}

/**
 * One shift for both eyes, by a search along twelve directions, each bisected:
 * clearing one edge moves the pair toward another, so descent never settled.
 * The target is the circle's own tightest margin plus the splash bonus, capped
 * by what the body's centre offers.
 */
function solve(trials: Trial[]): { x: number; y: number } {
  if (!trials.length) return { x: 0, y: 0 };
  const margin = (tx: number, ty: number) => {
    let m = Infinity;
    for (const t of trials) m = Math.min(m, tightest(t.outline, t.capsules, tx, ty));
    return m;
  };
  let needed = Infinity;
  for (const t of trials) needed = Math.min(needed, tightest(t.referenceOutline, t.reference, 0, 0));
  needed += SPLASH_BONUS;
  let mx = 0;
  let my = 0;
  const caps = trials[0]!.capsules;
  for (const e of caps) {
    mx -= e.x / caps.length;
    my -= e.y / caps.length;
  }
  const reach = Math.max(0.35 * R, Math.hypot(mx, my) * 1.25);
  needed = Math.min(needed, margin(mx, my));
  const start = margin(0, 0);
  if (start >= needed && start >= 0) return { x: 0, y: 0 };
  const target = Math.max(needed, 0);

  let bestX = 0;
  let bestY = 0;
  let bestNorm = Infinity;
  let fallbackX = 0;
  let fallbackY = 0;
  let fallback = start;
  for (let d = 0; d < DIRECTIONS; d++) {
    const a = (d / DIRECTIONS) * Math.PI * 2;
    const ux = Math.cos(a);
    const uy = Math.sin(a);
    if (margin(ux * reach, uy * reach) < target) {
      for (const k of [0.3, 0.6, 1]) {
        const m = margin(ux * reach * k, uy * reach * k);
        if (m > fallback) {
          fallback = m;
          fallbackX = ux * reach * k;
          fallbackY = uy * reach * k;
        }
      }
      continue;
    }
    let lo = 0;
    let hi = reach;
    for (let i = 0; i < BISECTIONS; i++) {
      const mid = (lo + hi) / 2;
      if (margin(ux * mid, uy * mid) >= target) hi = mid;
      else lo = mid;
    }
    if (hi < bestNorm) {
      bestNorm = hi;
      bestX = ux * hi;
      bestY = uy * hi;
    }
  }
  const x = bestNorm === Infinity ? fallbackX : bestX;
  const y = bestNorm === Infinity ? fallbackY : bestY;
  return { x: +(x / R).toFixed(6), y: +(y / R).toFixed(6) };
}

/** Sampled once if nothing the solver reads moves, else at three times across 24 s. */
function times(def: StateDef): number[] {
  const signature = (p: Pose) =>
    JSON.stringify([p.gaze, p.split, p.eyes, p.body.rot, p.body.cx, p.body.cy, p.body.sx, p.body.sy]);
  if (signature(def.pose(0)) === signature(def.pose(DURATION[def.id]!))) return [0];
  return [0, 0.5, 1].map((k) => k * DURATION[def.id]!);
}

/** bloub's hold time for each state, which is the span its solver sampled. */
const DURATION: Record<string, number> = { idle: 2.4, notify: 2.2, "inkling-sway": 6 };

function faceOffset(def: StateDef, expression: Expression | null) {
  const trials: Trial[] = [];
  for (const t of times(def)) {
    const p = def.pose(t);
    const face: Face = expression && def.takesFace ? expression : p;
    const splash = outline(p.body, SPLASH);
    const round = outline(p.body, p.body.radii);
    for (const dy of [-WANDER_YAW, WANDER_YAW]) {
      for (const dp of [-WANDER_PITCH, WANDER_PITCH]) {
        const corner = {
          ...face,
          gaze: { yaw: face.gaze.yaw + dy, pitch: face.gaze.pitch + dp, roll: face.gaze.roll },
        };
        trials.push({
          capsules: capsules(corner, p.body, SPLASH),
          reference: capsules(corner, p.body, p.body.radii),
          outline: splash,
          referenceOutline: round,
        });
      }
    }
  }
  return solve(trials);
}

/** Every face offset the app can ask for, keyed `state|expression` ("" for the state's own face). */
function faceOffsetTable(): Record<string, { x: number; y: number }> {
  const table: Record<string, { x: number; y: number }> = {};
  for (const def of STATE_BY_ID.values()) {
    if (!def.restBody) continue;
    table[`${def.id}|`] = faceOffset(def, null);
    if (!def.takesFace) continue;
    for (const e of EXPRESSIONS) table[`${def.id}|${e.id}`] = faceOffset(def, e);
  }
  return table;
}

export function faceOffsetSource(): string {
  const rows = Object.entries(faceOffsetTable())
    .map(([key, { x, y }]) => `  "${key}": [${x}, ${y}],`)
    .join("\n");
  return (
    "// Written by tools/mascot/face-offsets.ts: where each face sits on the splash body, in body radii.\n" +
    "// A test re-solves every entry, so edit the faces or states and run the tool, not this file.\n" +
    `export const FACE_OFFSETS: Readonly<Record<string, readonly [number, number]>> = {\n${rows}\n};\n`
  );
}

if (import.meta.main) {
  writeFileSync(
    resolve(import.meta.dir, "../../apps/renderer/src/mascot/figure/faceOffsets.ts"),
    faceOffsetSource(),
  );
}
