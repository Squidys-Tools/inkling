/**
 * Marching squares over the CPU field, for the static artifacts (README still,
 * installer page). Same body function the shader runs, so the exported SVG is
 * the mascot, not a redrawing of it.
 */
import { bodySdf, HALF, type FieldFrame } from "../../apps/renderer/src/mascot/field/evaluate.ts";

export type Polyline = [number, number][];

/** Grid step in body radii. 0.004 is ~0.7px on a 316px drawing. */
const STEP = 0.004;

type Edge = { x: number; y: number };

function interp(a: number, b: number, va: number, vb: number): number {
  const t = va === vb ? 0.5 : va / (va - vb);
  return a + (b - a) * t;
}

/**
 * Contours of `sdf < 0`, as closed loops. Cell corners are sampled once into a
 * grid, so the cost is one field evaluation per point.
 */
export function contours(frame: Pick<FieldFrame, "body">, view = HALF): Polyline[] {
  const n = Math.ceil((view * 2) / STEP);
  const grid = new Float32Array((n + 1) * (n + 1));
  for (let j = 0; j <= n; j++) {
    for (let i = 0; i <= n; i++) {
      const x = -view + i * STEP;
      const y = -view + j * STEP;
      grid[j * (n + 1) + i] = bodySdf(frame, x, y);
    }
  }
  const segments: [Edge, Edge][] = [];
  const at = (i: number, j: number) => grid[j * (n + 1) + i]!;
  const point = (i: number, j: number, i2: number, j2: number): Edge => {
    const va = at(i, j);
    const vb = at(i2, j2);
    const t = interp(-view + i * STEP, -view + i2 * STEP, va, vb);
    const ty = interp(-view + j * STEP, -view + j2 * STEP, va, vb);
    return i2 === i ? { x: -view + i * STEP, y: ty } : { x: t, y: -view + j * STEP };
  };
  for (let j = 0; j < n; j++) {
    for (let i = 0; i < n; i++) {
      const a = at(i, j);
      const b = at(i + 1, j);
      const c = at(i + 1, j + 1);
      const d = at(i, j + 1);
      const bits = (a < 0 ? 1 : 0) | (b < 0 ? 2 : 0) | (c < 0 ? 4 : 0) | (d < 0 ? 8 : 0);
      if (bits === 0 || bits === 15) continue;
      const top = () => point(i, j, i + 1, j);
      const right = () => point(i + 1, j, i + 1, j + 1);
      const bottom = () => point(i, j + 1, i + 1, j + 1);
      const left = () => point(i, j, i, j + 1);
      const push = (p: Edge, q: Edge) => segments.push([p, q]);
      switch (bits) {
        case 1:
          push(left(), top());
          break;
        case 2:
          push(top(), right());
          break;
        case 3:
          push(left(), right());
          break;
        case 4:
          push(right(), bottom());
          break;
        case 5:
          push(left(), bottom());
          push(top(), right());
          break;
        case 6:
          push(top(), bottom());
          break;
        case 7:
          push(left(), bottom());
          break;
        case 8:
          push(bottom(), left());
          break;
        case 9:
          push(bottom(), top());
          break;
        case 10:
          push(bottom(), right());
          push(top(), left());
          break;
        case 11:
          push(bottom(), right());
          break;
        case 12:
          push(right(), left());
          break;
        case 13:
          push(right(), top());
          break;
        case 14:
          push(top(), left());
          break;
      }
    }
  }
  return chain(segments);
}

function chain(segments: [Edge, Edge][]): Polyline[] {
  const key = (p: Edge) => `${p.x.toFixed(5)},${p.y.toFixed(5)}`;
  const starts = new Map<string, number[]>();
  segments.forEach((segment, index) => {
    const list = starts.get(key(segment[0])) ?? [];
    list.push(index);
    starts.set(key(segment[0]), list);
  });
  const used = new Array(segments.length).fill(false);
  const loops: Polyline[] = [];
  for (let start = 0; start < segments.length; start++) {
    if (used[start]) continue;
    used[start] = true;
    const loop: Polyline = [[segments[start]![0].x, segments[start]![0].y]];
    let current = segments[start]![1];
    for (let guard = 0; guard < segments.length; guard++) {
      loop.push([current.x, current.y]);
      const next = (starts.get(key(current)) ?? []).find((index) => !used[index]);
      if (next === undefined) break;
      used[next] = true;
      current = segments[next]![1];
      if (next === start) break;
    }
    loops.push(loop);
  }
  return loops;
}

/** Ramer–Douglas–Peucker, in body radii. */
export function simplify(points: Polyline, epsilon = 0.003): Polyline {
  if (points.length < 4) return points;
  const first = points[0]!;
  const last = points[points.length - 1]!;
  let index = -1;
  let max = 0;
  for (let i = 1; i < points.length - 1; i++) {
    const p = points[i]!;
    const dx = last[0] - first[0];
    const dy = last[1] - first[1];
    const len = Math.hypot(dx, dy) || 1;
    const dist = Math.abs(dy * (p[0] - first[0]) - dx * (p[1] - first[1])) / len;
    if (dist > max) {
      max = dist;
      index = i;
    }
  }
  if (max <= epsilon || index < 0) return [first, last];
  return [
    ...simplify(points.slice(0, index + 1), epsilon).slice(0, -1),
    ...simplify(points.slice(index), epsilon),
  ];
}

export function toPath(loops: Polyline[], scale: number): string {
  return loops
    .map((loop) => {
      const simplified = simplify(loop);
      const head = simplified[0]!;
      const body = simplified
        .slice(1)
        .map(([x, y]) => `L${(x * scale).toFixed(1)} ${(y * scale).toFixed(1)}`)
        .join("");
      return `M${(head[0] * scale).toFixed(1)} ${(head[1] * scale).toFixed(1)}${body}Z`;
    })
    .join("");
}
