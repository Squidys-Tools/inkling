/**
 * Canvas painter for a mesh frame. Geometry goes straight into the context's
 * current path as curves: no SVG string, no Path2D built from one, and no
 * offscreen layer — the eye holes are subpaths filled with the even-odd rule,
 * and repaints are clipped to the band that actually changed.
 */
import type { Frame } from "./geometry";
import { HALF } from "./geometry";

/** The 2D context a canvas or an OffscreenCanvas gives; the painter uses no window-only call. */
type Canvas2D = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

export interface Ink {
  ink: string;
  /** Filled behind the ink so the eye holes show paper; null leaves them clear. */
  paper: string | null;
  notification: string;
}

type Bounds = { left: number; top: number; right: number; bottom: number };

/** Catmull-Rom through ring points, as cubic Béziers. Tension matches the shipped outline. */
function addClosed(ctx: Canvas2D, points: Float32Array, count: number) {
  if (count < 3) return;
  const p = (i: number) => {
    const k = ((i % count) + count) % count;
    return [points[2 * k]!, points[2 * k + 1]!] as const;
  };
  const t = 1 / 6;
  let [x, y] = p(0);
  ctx.moveTo(x, y);
  for (let i = 0; i < count; i++) {
    const [ax, ay] = p(i - 1);
    const [bx, by] = p(i);
    const [cx, cy] = p(i + 1);
    const [dx, dy] = p(i + 2);
    ctx.bezierCurveTo(
      bx + (cx - ax) * t,
      by + (cy - ay) * t,
      cx - (dx - bx) * t,
      cy - (dy - by) * t,
      cx,
      cy,
    );
    x = cx;
    y = cy;
  }
  ctx.closePath();
}

/** A traced ink loop: quadratic curves through edge midpoints, so the grid does not show. */
function addSmoothClosed(ctx: Canvas2D, points: Float32Array) {
  const n = points.length / 2;
  if (n < 3) return;
  const midX = (i: number) => {
    const j = (i + 1) % n;
    return (points[2 * i]! + points[2 * j]!) / 2;
  };
  const midY = (i: number) => {
    const j = (i + 1) % n;
    return (points[2 * i + 1]! + points[2 * j + 1]!) / 2;
  };
  ctx.moveTo(midX(n - 1), midY(n - 1));
  for (let i = 0; i < n; i++)
    ctx.quadraticCurveTo(points[2 * i]!, points[2 * i + 1]!, midX(i), midY(i));
  ctx.closePath();
}

/** Appends the eye capsules and the dot's notch as holes of the path being built. */
function addHoles(ctx: Canvas2D, frame: Frame) {
  for (let i = 0; i < frame.holeCount; i++) {
    const eye = frame.holes[i]!;
    ctx.save();
    ctx.transform(eye.ax, eye.ay * eye.k, eye.cx, eye.cy * eye.k, eye.x, eye.y);
    const r = Math.min(eye.w, eye.h) / 2;
    ctx.roundRect(-eye.w / 2, -eye.h / 2, eye.w, eye.h, r);
    ctx.restore();
  }
  if (frame.notch) {
    const notch = frame.notch;
    ctx.moveTo(notch.x + notch.r, notch.y);
    ctx.arc(notch.x, notch.y, notch.r, 0, Math.PI * 2);
  }
}

/** The same outline as an SVG path string, for the README exporter and tests. */
export function outlinePath(points: Float32Array, count: number): string {
  if (count < 3) return "";
  const r = (v: number) => Math.round(v * 100) / 100;
  const p = (i: number) => {
    const k = ((i % count) + count) % count;
    return [points[2 * k]!, points[2 * k + 1]!] as const;
  };
  const t = 1 / 6;
  const [x, y] = p(0);
  let d = `M${r(x)} ${r(y)}`;
  for (let i = 0; i < count; i++) {
    const [ax, ay] = p(i - 1);
    const [bx, by] = p(i);
    const [cx, cy] = p(i + 1);
    const [dx, dy] = p(i + 2);
    d += `C${r(bx + (cx - ax) * t)} ${r(by + (cy - ay) * t)} ${r(cx - (dx - bx) * t)} ${r(cy - (dy - by) * t)} ${r(cx)} ${r(cy)}`;
  }
  return `${d}Z`;
}

const viewScale = (width: number) => width / (HALF * 2);

function deviceBounds(frame: Frame, scale: number, width: number, height: number): Bounds {
  const ox = width / 2;
  const oy = height / 2;
  return {
    left: Math.max(0, ox + frame.left * scale - 1),
    top: Math.max(0, oy + frame.top * scale - 1),
    right: Math.min(width, ox + frame.right * scale + 1),
    bottom: Math.min(height, oy + frame.bottom * scale + 1),
  };
}

/** Paints `frame`; returns the device rectangle it touched. */
export function drawMesh(ctx: Canvas2D, frame: Frame, paint: Ink, previous: Bounds | null): Bounds {
  const { width, height } = ctx.canvas;
  const scale = viewScale(width);
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  const bounds = deviceBounds(frame, scale, width, height);
  const dirty = previous
    ? {
        left: Math.max(0, Math.min(previous.left, bounds.left)),
        top: Math.max(0, Math.min(previous.top, bounds.top)),
        right: Math.min(width, Math.max(previous.right, bounds.right)),
        bottom: Math.min(height, Math.max(previous.bottom, bounds.bottom)),
      }
    : { left: 0, top: 0, right: width, bottom: height };
  ctx.clearRect(dirty.left, dirty.top, dirty.right - dirty.left, dirty.bottom - dirty.top);
  ctx.save();
  ctx.beginPath();
  ctx.rect(dirty.left, dirty.top, dirty.right - dirty.left, dirty.bottom - dirty.top);
  ctx.clip();
  ctx.setTransform(scale, 0, 0, scale, width / 2, height / 2);

  // Puff particles sit behind the body, as the shipped burst's dots do.
  if (frame.particleCount > 0) {
    ctx.fillStyle = paint.ink;
    for (let i = 0; i < frame.particleCount; i++) {
      const dot = frame.particles[i]!;
      ctx.globalAlpha = dot.alpha;
      ctx.beginPath();
      ctx.arc(dot.x, dot.y, dot.r, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.globalAlpha = 1;
  }

  if (frame.ink) {
    // The merged field already includes the drops and the shards.
    ctx.beginPath();
    for (const loop of frame.ink) addSmoothClosed(ctx, loop);
    addHoles(ctx, frame);
    if (paint.paper) {
      ctx.fillStyle = paint.paper;
      ctx.fill();
    }
    ctx.fillStyle = paint.ink;
    ctx.fill("evenodd");
  } else {
    for (let p = 0; p < frame.partCount; p++) {
      const part = frame.parts[p]!;
      ctx.beginPath();
      addClosed(ctx, part, frame.partLengths[p]!);
      if (p === 0) addHoles(ctx, frame);
      if (paint.paper && p === 0) {
        // Nonzero fills the whole body, eye subpaths included, so the holes the
        // ink pass cuts fall through to paper rather than to the page.
        ctx.fillStyle = paint.paper;
        ctx.fill();
      }
      // The intact body needs even-odd for its eye holes; a fragment sector is a
      // simple loop whose inner return path even-odd would cancel out.
      const intact = frame.partCount === 1;
      ctx.fillStyle = paint.ink;
      ctx.fill(p === 0 && intact ? "evenodd" : "nonzero");
    }

    for (let i = 0; i < frame.dropCount; i++) {
      const drop = frame.drops[i]!;
      ctx.globalAlpha = drop.alpha;
      ctx.fillStyle = paint.ink;
      ctx.beginPath();
      ctx.arc(drop.x, drop.y, drop.r, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.globalAlpha = 1;
  }

  if (frame.notif) {
    ctx.fillStyle = paint.notification;
    ctx.beginPath();
    ctx.arc(frame.notif.x, frame.notif.y, frame.notif.r, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.restore();
  return bounds;
}

/** Draws only the eyes, for the search field's crop. */
export function drawMeshEyes(
  ctx: Canvas2D,
  frame: Frame,
  ink: string,
  view: { x: number; y: number; width: number; height: number },
) {
  const scale = ctx.canvas.width / view.width;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
  ctx.setTransform(scale, 0, 0, scale, -view.x * scale, -view.y * scale);
  ctx.fillStyle = ink;
  for (let i = 0; i < frame.holeCount; i++) {
    const eye = frame.holes[i]!;
    ctx.save();
    ctx.transform(eye.ax, eye.ay * eye.k, eye.cx, eye.cy * eye.k, eye.x, eye.y);
    ctx.beginPath();
    ctx.roundRect(-eye.w / 2, -eye.h / 2, eye.w, eye.h, Math.min(eye.w, eye.h) / 2);
    ctx.fill();
    ctx.restore();
  }
}

/** One eye as a centred capsule path, for the exporters. */
export function capsulePath(w: number, h: number): string {
  const hw = w / 2;
  const hh = h / 2;
  const r = Math.min(hw, hh);
  return `M${-hw} ${-hh + r}A${r} ${r} 0 0 1 ${-hw + r} ${-hh}L${hw - r} ${-hh}A${r} ${r} 0 0 1 ${hw} ${-hh + r}L${hw} ${hh - r}A${r} ${r} 0 0 1 ${hw - r} ${hh}L${-hw + r} ${hh}A${r} ${r} 0 0 1 ${-hw} ${hh - r}Z`;
}
