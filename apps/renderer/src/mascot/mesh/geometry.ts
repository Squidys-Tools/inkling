/**
 * Ring → frame. One pass over 48 vertices produces the outline, the fragments
 * an explosion throws off, the eyes and the particles; everything it returns
 * is plain numbers in viewBox units, so the same frame feeds the canvas painter
 * and the SVG exporter.
 */
import { blinkScale, eyePoses } from "../bot/face";
import { NOTIF_ANGLE, NOTIF_DIST, NOTIF_MARGIN, NOTIF_POP, NOTIF_R } from "../bot/decor";
import { type Anim, type BodyState, type Face } from "./rig";
import { inkContours, type InkBlob } from "./field";
import { EYE_OFFSETS } from "./eyefit.generated";

export const RING = 64;
const R = 100;
export const HALF = 158;
const TAU = Math.PI * 2;
const PEAK = 1.06;

interface PlacedEye {
  /** centre in viewBox units */
  x: number;
  y: number;
  /** tangent frame, SVG matrix(a,b,c,d) */
  ax: number;
  ay: number;
  cx: number;
  cy: number;
  w: number;
  h: number;
  /** vertical blink squash */
  k: number;
  alpha: number;
}

interface Particle {
  x: number;
  y: number;
  r: number;
  alpha: number;
}

export interface Frame {
  /** outline pieces, viewBox units; piece 0 is the body and carries the holes */
  parts: Float32Array[];
  partCount: number;
  /** vertices used in each part */
  partLengths: number[];
  holes: PlacedEye[];
  holeCount: number;
  notch: { x: number; y: number; r: number } | null;
  notif: { x: number; y: number; r: number } | null;
  particles: Particle[];
  particleCount: number;
  /** Droplets falling off the rim while the body drips. */
  drops: Particle[];
  dropCount: number;
  bodyAlpha: number;
  /** The merged ink silhouette, when the anim draws through the field. */
  ink: Float32Array[] | null;
  /** device-independent extent of everything drawn */
  left: number;
  top: number;
  right: number;
  bottom: number;
  /** sum of |Δvertex| against the last build, for the player's paint gate */
  moved: number;
}

/** Deterministic per-anim constants: fragment and particle direction jitter. */
function seeded(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

interface Burst {
  dir: number;
  speed: number;
  size: number;
}

const bursts = new Map<string, Burst[]>();

function burstFor(anim: Anim, count: number, seed: number): Burst[] {
  const cached = bursts.get(anim.id);
  if (cached && cached.length === count) return cached;
  const rng = seeded(seed);
  const out = Array.from({ length: count }, () => ({
    dir: rng() * TAU,
    speed: 0.55 + rng() * 0.75,
    size: 0.5 + rng() * 0.8,
  }));
  bursts.set(anim.id, out);
  return out;
}

const clusterSeeds = new Map<string, { offset: number; spin: number; dist: number }[]>();

function clustersFor(anim: Anim, count: number): { offset: number; spin: number; dist: number }[] {
  const cached = clusterSeeds.get(anim.id);
  if (cached && cached.length === count) return cached;
  const rng = seeded(anim.id.length * 7919 + count);
  const out = Array.from({ length: count }, () => ({
    offset: rng() * 0.6,
    spin: (rng() - 0.5) * 1.6,
    dist: 0.55 + rng() * 0.7,
  }));
  clusterSeeds.set(anim.id, out);
  return out;
}

/** Ray from the centre through `angle` against the ring; 1 when it misses. */
export function edgeAtAngle(points: Float32Array, angle: number): number {
  return edgeAt(points, angle);
}

function edgeAt(points: Float32Array, angle: number): number {
  const dx = Math.cos(angle);
  const dy = Math.sin(angle);
  let best = 0;
  for (let i = 0; i < RING; i++) {
    const j = (i + 1) % RING;
    const ax = points[2 * i]!;
    const ay = points[2 * i + 1]!;
    const ex = points[2 * j]! - ax;
    const ey = points[2 * j + 1]! - ay;
    const den = dx * ey - dy * ex;
    if (Math.abs(den) < 1e-9) continue;
    const px = ax;
    const py = ay;
    const t = (px * ey - py * ex) / den;
    const u = (px * dy - py * dx) / den;
    if (t > best && u >= 0 && u <= 1) best = t;
  }
  return best || 1;
}

const scratch = {
  radii: new Float32Array(RING),
  body: new Float32Array(RING * 2),
  parts: Array.from({ length: 9 }, () => new Float32Array(RING * 2)),
  prev: new Float32Array(RING * 2),
  retreat: new Float32Array(RING * 2),
  initialised: false,
  eyes: [] as PlacedEye[],
  blobs: [] as InkBlob[],
  scaled: new Float32Array(RING * 2),
  particles: [] as Particle[],
  drops: [] as Particle[],
  frame: null as Frame | null,
};

function eyePool(index: number): PlacedEye {
  let eye = scratch.eyes[index];
  if (!eye) {
    eye = { x: 0, y: 0, ax: 1, ay: 0, cx: 0, cy: 1, w: 0, h: 0, k: 1, alpha: 1 };
    scratch.eyes[index] = eye;
  }
  return eye;
}

function dropPool(index: number): Particle {
  let dot = scratch.drops[index];
  if (!dot) {
    dot = { x: 0, y: 0, r: 0, alpha: 0 };
    scratch.drops[index] = dot;
  }
  return dot;
}

function particlePool(index: number): Particle {
  let dot = scratch.particles[index];
  if (!dot) {
    dot = { x: 0, y: 0, r: 0, alpha: 0 };
    scratch.particles[index] = dot;
  }
  return dot;
}

/** The ring before splitting, at time `t`, written into `out`. */
function buildRing(body: BodyState, t: number, out: Float32Array) {
  let peak = 0;
  for (let i = 0; i < RING; i++) {
    const a = (i / RING) * TAU;
    let r = 1;
    for (const lobe of body.lobes) r += lobe[1] * Math.cos(lobe[0] * a + lobe[3] + lobe[2]);
    scratch.radii[i] = r;
    if (r > peak) peak = r;
  }
  const norm = PEAK / (peak || 1);
  const cosLean = Math.cos(body.lean);
  const sinLean = Math.sin(body.lean);
  for (let i = 0; i < RING; i++) {
    const a = (i / RING) * TAU;
    const r = scratch.radii[i]! * norm;
    let x = Math.cos(a) * r * body.sx * body.breath;
    let y = Math.sin(a) * r * body.sy;
    const lx = x * cosLean - y * sinLean;
    const ly = x * sinLean + y * cosLean;
    x = lx;
    y = ly;
    if (body.shear) x += body.shear * 0.35 * y;
    if (body.lift) y -= body.lift * body.sy;
    if (body.droop) {
      const down = y > 0 ? y : 0;
      y += body.droop * (0.28 * down * down + 0.05 * down);
      x *= 1 + body.droop * 0.16 * down;
      if (y < 0) {
        // The top settles onto the sagging body and narrows, so the silhouette
        // becomes a pear rather than a stretched ball.
        y *= 1 - body.droop * 0.12;
        x *= 1 - body.droop * 0.16;
      }
    }
    if (body.drip) {
      const angle = Math.atan2(y, x);
      for (let k = 0; k < 3; k++) {
        const tongue = 1.35 + k * 0.55 + Math.sin(t * 0.7 + k * 2.1) * 0.1;
        let delta = angle - tongue;
        while (delta > Math.PI) delta -= TAU;
        while (delta < -Math.PI) delta += TAU;
        const width = Math.max(0, 1 - (delta / 0.46) ** 2);
        const window = width * width;
        const neck = Math.max(0, 1 - (delta / 0.8) ** 2);
        y += body.drip * (0.26 + 0.09 * Math.sin(t * 0.9 + k)) * window;
        // The tongue curls as it falls: the rim crosses over itself, which a
        // radial profile can never do.
        x += body.drip * 0.1 * window * Math.sin(t * 0.45 + k * 1.7);
        x *= 1 - body.drip * 0.1 * window;
        if (neck <= 0) continue;
      }
    }
    out[2 * i] = x * R;
    out[2 * i + 1] = y * R;
  }
}

/** Rigid transform of one contiguous run of ring vertices, as a lens-shaped fragment. */
function emitFragment(
  src: Float32Array,
  start: number,
  end: number,
  cx: number,
  cy: number,
  angle: number,
  scale: number,
  distance: number,
  out: Float32Array,
) {
  const ca = Math.cos(angle);
  const sa = Math.sin(angle);
  const pushX = Math.cos(Math.atan2(cy, cx)) * distance;
  const pushY = Math.sin(Math.atan2(cy, cx)) * distance;
  const n = end - start;
  let o = 0;
  for (let i = 0; i < n; i++) {
    const vi = (start + i) % RING;
    let x = src[2 * vi]! - cx;
    let y = src[2 * vi + 1]! - cy;
    const sx = x * ca - y * sa;
    const sy = x * sa + y * ca;
    x = cx + sx * scale + pushX;
    y = cy + sy * scale + pushY;
    out[o++] = x;
    out[o++] = y;
  }
  // Come back along the same angles at 55% of the radius from the body's
  // centre: a thick wedge, so a fragment reads as a piece of ink rather than a
  // sliver of an arc.
  for (let i = n - 1; i >= 0; i--) {
    const vi = (start + i) % RING;
    const x = src[2 * vi]! * 0.55 + pushX;
    const y = src[2 * vi + 1]! * 0.55 + pushY;
    out[o++] = x;
    out[o++] = y;
  }
  return o / 2;
}

const ZERO = { x: 0, y: 0 };

export function buildFrame(
  anim: Anim,
  body: BodyState,
  face: Face,
  faceId: string,
  gaze: { yaw: number; pitch: number; roll: number },
  lid: number,
  drift: { x: number; y: number },
  t: number,
): Frame {
  if (!scratch.frame) {
    scratch.frame = {
      parts: scratch.parts,
      partCount: 0,
      partLengths: [],
      holes: scratch.eyes,
      holeCount: 0,
      ink: null,
      notch: null,
      notif: null,
      particles: scratch.particles,
      particleCount: 0,
      drops: scratch.drops,
      dropCount: 0,
      bodyAlpha: 1,
      left: 0,
      top: 0,
      right: 0,
      bottom: 0,
      moved: 0,
    };
  }
  const frame = scratch.frame;
  scratch.blobs.length = 0;
  buildRing(body, t, scratch.body);

  // Displacement against the previous build: the paint gate in the player.
  let moved = 0;
  if (scratch.initialised) {
    for (let i = 0; i < RING * 2; i++) moved += Math.abs(scratch.body[i]! - scratch.prev[i]!);
  }
  scratch.prev.set(scratch.body);
  scratch.initialised = true;
  frame.moved = moved;

  let left = Infinity;
  let top = Infinity;
  let right = -Infinity;
  let bottom = -Infinity;

  const shatter = anim.shatter;
  let progress = 0;
  if (shatter) {
    progress = (t - shatter.at) / shatter.life;
    // Hold the whole body before the burst and after the reform.
    if (progress < 0 || progress > 1) progress = 0;
  }

  frame.partCount = 0;
  frame.bodyAlpha = 1;
  if (progress > 0) {
    const count = Math.min(shatter!.count, 8);
    const clusters = clustersFor(anim, count);
    const envelope = Math.sin(Math.PI * progress);
    const per = Math.floor(RING / count);
    for (let k = 0; k < count; k++) {
      const start = k * per;
      const end = k === count - 1 ? RING : start + per;
      let cx = 0;
      let cy = 0;
      for (let i = start; i < end; i++) {
        cx += scratch.body[2 * i]!;
        cy += scratch.body[2 * i + 1]!;
      }
      cx /= end - start;
      cy /= end - start;
      const seed = clusters[k]!;
      const angle = seed.spin * envelope + seed.offset * progress;
      const distance = shatter!.spread * R * envelope * seed.dist;
      const scale = 1 + 0.22 * envelope - 0.1 * progress;
      const n = emitFragment(
        scratch.body,
        start,
        end,
        cx,
        cy,
        angle,
        scale,
        distance,
        scratch.parts[k]!,
      );
      for (let i = 0; i < n; i++) {
        const x = scratch.parts[k]![2 * i]!;
        const y = scratch.parts[k]![2 * i + 1]!;
        if (x < left) left = x;
        if (y < top) top = y;
        if (x > right) right = x;
        if (y > bottom) bottom = y;
      }
      frame.partLengths[frame.partCount++] = n;
      if (anim.ink?.shards) {
        let reach = 0;
        for (let i = 0; i < n; i++) {
          const dx = scratch.parts[k]![2 * i]! - cx;
          const dy = scratch.parts[k]![2 * i + 1]! - cy;
          reach = Math.max(reach, Math.hypot(dx, dy));
        }
        const push = Math.atan2(cy, cx);
        const unitX = Math.cos(push);
        const unitY = Math.sin(push);
        // Two circles per fragment, the outer one smaller: a droplet with a tail,
        // so the burst reads as thrown ink rather than as floating balls.
        scratch.blobs.push({ x: cx + unitX * distance, y: cy + unitY * distance, r: reach * 0.62 });
        scratch.blobs.push({
          x: cx + unitX * (distance + reach * 0.7),
          y: cy + unitY * (distance + reach * 0.7),
          r: reach * 0.3,
        });
      }
    }
    // The face is gone while the body is in pieces.
    frame.bodyAlpha = 1;
  } else {
    scratch.parts[0]!.set(scratch.body);
    for (let i = 0; i < RING; i++) {
      const x = scratch.body[2 * i]!;
      const y = scratch.body[2 * i + 1]!;
      if (x < left) left = x;
      if (y < top) top = y;
      if (x > right) right = x;
      if (y > bottom) bottom = y;
    }
    frame.partLengths[0] = RING;
    frame.partCount = 1;
  }

  // Eyes: the same sphere model as the shipped engine, fitted to the ring.
  frame.holeCount = 0;
  const eyesVisible = !(progress > 0.12) && frame.partCount === 1;
  const offset = anim.eyefit ? (EYE_OFFSETS[anim.eyefit]?.[faceId] ?? ZERO) : ZERO;
  if (eyesVisible && face) {
    const poses = eyePoses(gaze, R, face.split);
    for (let i = 0; i < 2; i++) {
      const pose = poses[i]!;
      if (pose.depth <= 0.02) continue;
      const fit = anim.steadyFace ? 1 : edgeAt(scratch.body, Math.atan2(pose.y, pose.x)) / R;
      const cfg = face.eyes[i]!;
      const phi = (cfg.tilt * Math.PI) / 180;
      const cos = Math.cos(phi);
      const sin = Math.sin(phi);
      const eye = eyePool(frame.holeCount++);
      eye.w = cfg.w * R;
      eye.h = cfg.h * R;
      eye.ax = pose.a * cos + pose.c * sin;
      eye.ay = pose.b * cos + pose.d * sin;
      eye.cx = -pose.a * sin + pose.c * cos;
      eye.cy = -pose.b * sin + pose.d * cos;
      eye.k = blinkScale(Math.min(lid, cfg.open));
      eye.x = pose.x * fit + (drift.x + offset.x) * R;
      eye.y = pose.y * fit + (drift.y + offset.y) * R;
      eye.alpha = Math.min(1, pose.depth / 0.12);
    }
    // An ink-deformed body moves away from the baked eye offsets, so the face
    // is pushed back inside against the drawn ring.
    if (anim.steadyFace || anim.ink) keepFaceInside(frame, scratch.body);
    for (let i = 0; i < frame.holeCount; i++) {
      const eye = frame.holes[i]!;
      const reach = Math.max(eye.w, eye.h) / 2;
      if (eye.x - reach < left) left = eye.x - reach;
      if (eye.y - reach < top) top = eye.y - reach;
      if (eye.x + reach > right) right = eye.x + reach;
      if (eye.y + reach > bottom) bottom = eye.y + reach;
    }
  }

  // Particles from the burst: a deterministic sidecar, drawn behind the body.
  frame.particleCount = 0;
  const puff = anim.puff;
  if (puff) {
    const since = t - puff.at;
    if (since >= 0 && since <= puff.life) {
      const factors = burstFor(anim, puff.count, 13);
      const fade = Math.pow(1 - since / puff.life, 1.4);
      for (let i = 0; i < puff.count; i++) {
        const burst = factors[i]!;
        const dot = particlePool(frame.particleCount++);
        dot.x = (Math.cos(burst.dir) * burst.speed * since + drift.x) * R;
        dot.y =
          (Math.sin(burst.dir) * burst.speed * since + puff.gravity * since * since + drift.y) * R;
        dot.r = puff.size * burst.size * R * (0.4 + 0.6 * fade);
        dot.alpha = fade;
        if (dot.x - dot.r < left) left = dot.x - dot.r;
        if (dot.y - dot.r < top) top = dot.y - dot.r;
        if (dot.x + dot.r > right) right = dot.x + dot.r;
        if (dot.y + dot.r > bottom) bottom = dot.y + dot.r;
      }
    }
  }

  // Droplets leave the lower rim while the body drips. They read as separate
  // ink beads rather than as the outline notching inward.
  frame.dropCount = 0;
  if (body.drip > 0.12) {
    for (let k = 0; k < 3; k++) {
      const angle = 1.35 + k * 0.55 + Math.sin(t * 0.7 + k * 2.1) * 0.1;
      const phase = (((t * (0.35 + k * 0.07) + k * 0.41) % 1) + 1) % 1;
      const rim = edgeAt(scratch.body, angle);
      const fall = (0.02 + phase * 0.12) * R;
      const drop = dropPool(frame.dropCount++);
      drop.x = Math.cos(angle) * (rim + fall);
      drop.y = Math.sin(angle) * (rim + fall);
      drop.r = (0.035 + 0.015 * Math.sin(k * 2.3)) * R * (1 - phase * 0.35);
      drop.alpha = Math.min(1, body.drip * 1.4) * (1 - phase * 0.75);
      if (drop.x - drop.r < left) left = drop.x - drop.r;
      if (drop.y - drop.r < top) top = drop.y - drop.r;
      if (drop.x + drop.r > right) right = drop.x + drop.r;
      if (drop.y + drop.r > bottom) bottom = drop.y + drop.r;
    }
  }

  // The notification dot, with the same 14% pop as the shipped state.
  frame.notif = null;
  frame.notch = null;
  if (anim.notif) {
    const p = Math.min(1, t / 0.45);
    const pop = 1 + (NOTIF_POP - 1) * Math.sin(p * Math.PI) * (1 - p * 0.35);
    const angle = (NOTIF_ANGLE * Math.PI) / 180;
    const fit = edgeAt(scratch.body, angle) / R;
    const notif = {
      x: (Math.cos(angle) * NOTIF_DIST * fit + drift.x) * R,
      y: (Math.sin(angle) * NOTIF_DIST * fit + drift.y) * R,
      r: NOTIF_R * (p < 1 ? pop : 1) * R,
    };
    frame.notif = notif;
    frame.notch = { x: notif.x, y: notif.y, r: notif.r + NOTIF_MARGIN * R };
    if (notif.x - notif.r < left) left = notif.x - notif.r;
    if (notif.y - notif.r < top) top = notif.y - notif.r;
    if (notif.x + notif.r > right) right = notif.x + notif.r;
    if (notif.y + notif.r > bottom) bottom = notif.y + notif.r;
  }

  frame.left = left;
  frame.top = top;
  frame.right = right;
  frame.bottom = bottom;
  frame.ink = null;
  const source = anim.ink;
  if (source) {
    if (source.drops) {
      for (let i = 0; i < frame.dropCount; i++) {
        const drop = frame.drops[i]!;
        if (drop.alpha > 0.35) scratch.blobs.push({ x: drop.x, y: drop.y, r: drop.r * 1.2 });
      }
    }
    if (source.puddle) {
      const swell = Math.min(1, 0.5 * body.droop + body.drip);
      const radius = (0.24 + 0.14 * swell) * R;
      const depth = (0.86 + 0.12 * swell) * R;
      for (let k = -2; k <= 2; k++) {
        const spread = k / 2;
        scratch.blobs.push({
          x: spread * radius * 1.5,
          y: depth - Math.abs(spread) * radius * 0.35,
          r: radius * (1 - Math.abs(spread) * 0.3),
        });
      }
      // Three strands hang out of the body and end in a bulb, so the sag reads
      // as ink pulling down, not as a wider circle.
      for (let k = 0; k < 3; k++) {
        const angle = 1.25 + k * 0.62;
        const along = 1.1 + 0.04 * Math.sin(t * 0.6 + k);
        const unitX = Math.cos(angle);
        const unitY = Math.sin(angle);
        const pull = swell * 0.15 * R;
        scratch.blobs.push({ x: unitX * along * R, y: unitY * along * R, r: 0.09 * R });
        scratch.blobs.push({
          x: unitX * (along * R + pull) + 0.02 * R * Math.sin(t + k),
          y: unitY * (along * R + pull),
          r: (0.12 + 0.04 * swell) * R,
        });
      }
    }
    // The core the droplets leave from, shrinking as they fly.
    const core = 1 - 0.3 * Math.sin(Math.PI * progress);
    for (let i = 0; i < RING * 2; i++) scratch.scaled[i] = scratch.body[i]! * core;
    frame.ink = inkContours(scratch.scaled, RING, scratch.blobs, { neck: source.neck * R });
  }
  return frame;
}

/** Slides the whole face inward until every capsule keeps a margin inside the ring. */
function keepFaceInside(frame: Frame, body: Float32Array) {
  const margin = 0.11 * R;
  for (let pass = 0; pass < 2; pass++) {
    let pushX = 0;
    let pushY = 0;
    for (let index = 0; index < frame.holeCount; index++) {
      const eye = frame.holes[index]!;
      const hw = eye.w / 2;
      const hh = eye.h / 2;
      const r = Math.min(hw, hh);
      let overflow = 0;
      for (let i = 0; i < 8; i++) {
        const a = (i / 8) * TAU;
        const ca = Math.cos(a);
        const sa = Math.sin(a);
        const px = Math.sign(ca) * (hw - r) + r * ca;
        const py = Math.sign(sa) * (hh - r) + r * sa;
        const qx = eye.x + eye.ax * px + eye.cx * py;
        const qy = eye.y + (eye.ay * px + eye.cy * py) * eye.k;
        overflow = Math.max(
          overflow,
          Math.hypot(qx, qy) + margin - edgeAt(body, Math.atan2(qy, qx)),
        );
      }
      if (overflow <= 0) continue;
      const length = Math.hypot(eye.x, eye.y) || 1;
      pushX -= (overflow * eye.x) / length;
      pushY -= (overflow * eye.y) / length;
    }
    if (pushX === 0 && pushY === 0) return;
    for (let index = 0; index < frame.holeCount; index++) {
      frame.holes[index]!.x += pushX;
      frame.holes[index]!.y += pushY;
    }
  }
}
