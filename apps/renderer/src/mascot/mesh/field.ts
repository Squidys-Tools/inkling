/**
 * The ink field: the body ring and its blobs united by a smooth maximum, so a
 * droplet keeps a soft neck to the blot instead of snapping apart. Sampled on a
 * small grid and traced, so `sample(t)` stays pure and cheap at 30 fps.
 */

/** A blob that joins the body in the field: a droplet, a shard, a puddle swell. */
export interface InkBlob {
  x: number;
  y: number;
  r: number;
}

/** Squared distance from a point to a segment, no square root. */
function segmentDistance2(px: number, py: number, ax: number, ay: number, bx: number, by: number) {
  const dx = bx - ax;
  const dy = by - ay;
  const length = dx * dx + dy * dy;
  let t = length > 0 ? ((px - ax) * dx + (py - ay) * dy) / length : 0;
  t = t < 0 ? 0 : t > 1 ? 1 : t;
  const qx = ax + dx * t - px;
  const qy = ay + dy * t - py;
  return qx * qx + qy * qy;
}

/** Even-odd crossing test, matching the painter's fill rule. */
function insidePolygon(points: Float32Array, count: number, px: number, py: number) {
  let inside = false;
  for (let i = 0, j = count - 1; i < count; j = i++) {
    const ax = points[2 * i]!;
    const ay = points[2 * i + 1]!;
    const bx = points[2 * j]!;
    const by = points[2 * j + 1]!;
    if (ay > py !== by > py && px < ((bx - ax) * (py - ay)) / (by - ay) + ax) inside = !inside;
  }
  return inside;
}

/** Signed distance to the ring: positive inside. `stride` decimates the polygon. */
function ringDistance(points: Float32Array, count: number, px: number, py: number, stride: number) {
  let best = Infinity;
  for (let i = 0; i < count; i += stride) {
    const j = (i + stride) % count;
    const d = segmentDistance2(
      px,
      py,
      points[2 * i]!,
      points[2 * i + 1]!,
      points[2 * j]!,
      points[2 * j + 1]!,
    );
    if (d < best) best = d;
  }
  const distance = Math.sqrt(best);
  return insidePolygon(points, count, px, py) ? distance : -distance;
}

/** Smooth union of two inside-positive distances; `k` is the width of the neck. */
function smoothMax(a: number, b: number, k: number) {
  const h = Math.sqrt((a - b) * (a - b) + k * k);
  return 0.5 * (a + b + h) - k * 0.5;
}

const smax = smoothMax;

export interface InkOptions {
  /** Neck width, in the same units as the ring (ball radius = 100). */
  neck: number;
  /** Grid cells along the longer side of the drawn bounds. */
  resolution?: number;
  /** Ring vertices to skip between distance samples; the traced curve hides the facets. */
  stride?: number;
}

/**
 * Traces the ink silhouette of `points` united with `blobs`. Returns closed
 * loops in ring units; an empty array means nothing was drawn.
 */
export function inkContours(
  points: Float32Array,
  count: number,
  blobs: readonly InkBlob[],
  { neck, resolution = 56, stride = 2 }: InkOptions,
): Float32Array[] {
  // The grid covers everything that could hold ink; a blob that pokes past the
  // ring's bounds would otherwise leave an open contour the walk cannot close.
  let left = Infinity;
  let top = Infinity;
  let right = -Infinity;
  let bottom = -Infinity;
  for (let i = 0; i < count; i++) {
    left = Math.min(left, points[2 * i]!);
    right = Math.max(right, points[2 * i]!);
    top = Math.min(top, points[2 * i + 1]!);
    bottom = Math.max(bottom, points[2 * i + 1]!);
  }
  for (const blob of blobs) {
    left = Math.min(left, blob.x - blob.r);
    right = Math.max(right, blob.x + blob.r);
    top = Math.min(top, blob.y - blob.r);
    bottom = Math.max(bottom, blob.y + blob.r);
  }
  const pad = neck * 3;
  left -= pad;
  top -= pad;
  right += pad;
  bottom += pad;
  const width = Math.max(1, right - left);
  const height = Math.max(1, bottom - top);
  const cell = Math.max(width, height) / resolution;
  const cols = Math.ceil(width / cell) + 1;
  const rows = Math.ceil(height / cell) + 1;

  // Sample the field on the grid. Positive is ink.
  const values = new Float32Array(cols * rows);
  for (let row = 0; row < rows; row++) {
    const y = top + row * cell;
    for (let col = 0; col < cols; col++) {
      const x = left + col * cell;
      let value = ringDistance(points, count, x, y, stride);
      for (let b = 0; b < blobs.length; b++) {
        const blob = blobs[b]!;
        const dx = x - blob.x;
        const dy = y - blob.y;
        const distance = blob.r - Math.sqrt(dx * dx + dy * dy);
        if (distance > value - neck * 2) value = smax(value, distance, neck);
      }
      values[row * cols + col] = value;
    }
  }

  // Filling at -neck/2 is what makes the smooth maximum a neck: surfaces up to
  // one neck apart stay joined. Crossings are keyed by their grid edge.
  const threshold = -neck * 0.5;
  const horizontal = (row: number, col: number) => row * cols + col; // edge (row,col)-(row,col+1)
  const vertical = (row: number, col: number) => cols * rows + row * cols + col; // (row,col)-(row+1,col)
  const pointsOf = new Map<number, [number, number]>();
  const across = (id: number, row: number, col: number, horizontalEdge: boolean) => {
    const cached = pointsOf.get(id);
    if (cached) return cached;
    let x: number;
    let y: number;
    if (horizontalEdge) {
      const a = values[row * cols + col]!;
      const b = values[row * cols + col + 1]!;
      const t = (threshold - a) / (b - a || 1e-9);
      x = left + (col + t) * cell;
      y = top + row * cell;
    } else {
      const a = values[row * cols + col]!;
      const b = values[(row + 1) * cols + col]!;
      const t = (threshold - a) / (b - a || 1e-9);
      x = left + col * cell;
      y = top + (row + t) * cell;
    }
    const point: [number, number] = [x, y];
    pointsOf.set(id, point);
    return point;
  };

  // Set link(a, b) below is a graph over edge crossings: a manifold contour
  // gives every node exactly two neighbours, so walking from any node returns
  // to it after one lap.
  const link = (a: number, b: number) => {
    const listA = adjacency.get(a);
    if (listA) listA.push(b);
    else adjacency.set(a, [b]);
    const listB = adjacency.get(b);
    if (listB) listB.push(a);
    else adjacency.set(b, [a]);
  };
  const adjacency = new Map<number, number[]>();
  for (let row = 0; row < rows - 1; row++) {
    for (let col = 0; col < cols - 1; col++) {
      const a = values[row * cols + col]! >= threshold; // top-left
      const b = values[row * cols + col + 1]! >= threshold; // top-right
      const c = values[(row + 1) * cols + col + 1]! >= threshold; // bottom-right
      const d = values[(row + 1) * cols + col]! >= threshold; // bottom-left
      const top = horizontal(row, col);
      const bottom = horizontal(row + 1, col);
      const leftEdge = vertical(row, col);
      const right = vertical(row, col + 1);
      const code = (a ? 1 : 0) | (b ? 2 : 0) | (c ? 4 : 0) | (d ? 8 : 0);
      // Ambiguous cells (5 and 10) are split into two segments, which keeps a
      // thin neck joined rather than punching a hole through it.
      switch (code) {
        case 1:
        case 14:
          link(leftEdge, top);
          break;
        case 2:
        case 13:
          link(top, right);
          break;
        case 3:
        case 12:
          link(leftEdge, right);
          break;
        case 4:
        case 11:
          link(right, bottom);
          break;
        case 6:
        case 9:
          link(top, bottom);
          break;
        case 7:
        case 8:
          link(leftEdge, bottom);
          break;
        case 5:
          link(leftEdge, top);
          link(right, bottom);
          break;
        case 10:
          link(top, right);
          link(leftEdge, bottom);
          break;
      }
    }
  }

  const loops: Float32Array[] = [];
  const used = new Set<string>();
  const key = (a: number, b: number) => (a < b ? `${a}:${b}` : `${b}:${a}`);
  for (const start of adjacency.keys()) {
    for (const first of adjacency.get(start)!) {
      if (used.has(key(start, first))) continue;
      const loop: number[] = [];
      let previous = start;
      let current = first;
      const push = (id: number) => {
        const horizontalEdge = id < cols * rows;
        const index = horizontalEdge ? id : id - cols * rows;
        const row = Math.floor(index / cols);
        const col = index - row * cols;
        const [x, y] = across(id, row, col, horizontalEdge);
        loop.push(x, y);
      };
      used.add(key(start, first));
      push(start);
      push(current);
      while (current !== start) {
        const neighbours = adjacency.get(current);
        if (!neighbours || neighbours.length < 2) break;
        const next = neighbours[0] === previous ? neighbours[1]! : neighbours[0]!;
        if (used.has(key(current, next))) break;
        used.add(key(current, next));
        previous = current;
        current = next;
        if (current !== start) push(current);
      }
      if (current === start && loop.length >= 6) loops.push(Float32Array.from(loop));
    }
  }
  return loops;
}
