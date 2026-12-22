import type { Frame, FrameEye } from "./figure/engine";
import { SAMPLES, VIEW_HALF } from "./figure/model";

/** The part of the figure's space a canvas shows. */
type View = { x: number; y: number; width: number; height: number };

const FIGURE_VIEW: View = {
  x: -VIEW_HALF,
  y: -VIEW_HALF,
  width: VIEW_HALF * 2,
  height: VIEW_HALF * 2,
};

/** The search field's smallest crop of the eyes; it also sets that canvas's proportions. */
export const EYES_VIEW: View = { x: -14, y: -88, width: 78, height: 80 };

/**
 * The search field's crop: the pair centred and grown to hold both eyes. Only
 * drift keeps the face near `EYES_VIEW`; notify, idle and sway move it far
 * outside, so a fixed crop would lose the eyes while jobs run.
 */
export function eyesView(frame: Frame): View {
  if (frame.eyes.length === 0) return EYES_VIEW;
  const pad = 4;
  const left = Math.min(...frame.eyes.map((eye) => eye.bounds.left)) - pad;
  const right = Math.max(...frame.eyes.map((eye) => eye.bounds.right)) + pad;
  const top = Math.min(...frame.eyes.map((eye) => eye.bounds.top)) - pad;
  const bottom = Math.max(...frame.eyes.map((eye) => eye.bounds.bottom)) + pad;
  const aspect = EYES_VIEW.height / EYES_VIEW.width;
  const width = Math.max(EYES_VIEW.width, right - left, (bottom - top) / aspect);
  const height = width * aspect;
  return { x: (left + right - width) / 2, y: (top + bottom - height) / 2, width, height };
}

/** A 2D surface, on the window or on a canvas transferred to a worker. */
export type Ctx2D = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

/** `paper: null` leaves the eyes and the notch see-through. */
type MascotPaint = { ink: string; paper: string | null; notification: string };

function viewTransform(ctx: Ctx2D, view: View) {
  const scale = ctx.canvas.width / view.width;
  ctx.setTransform(scale, 0, 0, scale, -view.x * scale, -view.y * scale);
}

/** Adds an eye's capsule, under its transform, to the path being built. */
function addEye(ctx: Ctx2D, eye: FrameEye) {
  const hw = Math.max(eye.w, 0.01) / 2;
  const hh = Math.max(eye.h, 0.01) / 2;
  const r = Math.min(hw, hh);
  ctx.save();
  ctx.transform(...eye.m);
  ctx.moveTo(-hw, -hh + r);
  ctx.arc(-hw + r, -hh + r, r, Math.PI, Math.PI * 1.5);
  ctx.arc(hw - r, -hh + r, r, Math.PI * 1.5, Math.PI * 2);
  ctx.arc(hw - r, hh - r, r, 0, Math.PI / 2);
  ctx.arc(-hw + r, hh - r, r, Math.PI / 2, Math.PI);
  ctx.closePath();
  ctx.restore();
}

/**
 * Adds the outline: a closed Catmull-Rom curve through the ring of points,
 * each cubic's handles a sixth of the way toward the neighbours.
 */
function addBody(ctx: Ctx2D, ring: Float64Array) {
  const n = SAMPLES;
  ctx.moveTo(ring[0]!, ring[1]!);
  for (let i = 0; i < n; i++) {
    const a = 2 * ((i + n - 1) % n);
    const b = 2 * i;
    const c = 2 * ((i + 1) % n);
    const d = 2 * ((i + 2) % n);
    ctx.bezierCurveTo(
      ring[b]! + (ring[c]! - ring[a]!) / 6,
      ring[b + 1]! + (ring[c + 1]! - ring[a + 1]!) / 6,
      ring[c]! - (ring[d]! - ring[b]!) / 6,
      ring[c + 1]! - (ring[d + 1]! - ring[b + 1]!) / 6,
      ring[c]!,
      ring[c + 1]!,
    );
  }
  ctx.closePath();
}

/** Whether (x, y) is inside the ring's polygon. */
function insideRing(ring: Float64Array, x: number, y: number) {
  let inside = false;
  for (let i = 0, j = SAMPLES - 1; i < SAMPLES; j = i++) {
    const xi = ring[2 * i]!;
    const yi = ring[2 * i + 1]!;
    const xj = ring[2 * j]!;
    const yj = ring[2 * j + 1]!;
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}

/**
 * Whether one even-odd fill cuts the eyes cleanly: every eye's box inside the
 * body, and no two boxes overlapping, since even-odd would refill the overlap.
 */
function oneFillCuts(frame: Frame) {
  const { eyes, body } = frame;
  for (const [i, { bounds: b }] of eyes.entries()) {
    if (
      !insideRing(body, b.left, b.top) ||
      !insideRing(body, b.right, b.top) ||
      !insideRing(body, b.left, b.bottom) ||
      !insideRing(body, b.right, b.bottom)
    ) {
      return false;
    }
    for (const { bounds: o } of eyes.slice(i + 1)) {
      if (b.left < o.right && o.left < b.right && b.top < o.bottom && o.top < b.bottom)
        return false;
    }
  }
  return true;
}

/** Clips away a hole: the area outside `addHole`, inside a rectangle far wider than any view. */
function clipOut(ctx: Ctx2D, addHole: () => void) {
  const far = VIEW_HALF * 8;
  ctx.beginPath();
  ctx.rect(-far, -far, far * 2, far * 2);
  addHole();
  ctx.clip("evenodd");
}

/**
 * The body in one fill: paper under the outline, then the ink with the eyes as
 * even-odd holes. A hole that may reach past the edge, where even-odd would
 * paint it, is clipped away instead: always the notch, and the eyes when a
 * look carries one out of the body.
 */
function drawBody(ctx: Ctx2D, frame: Frame, paint: MascotPaint) {
  ctx.save();
  if (frame.ink?.length) {
    // A traced loop has a vertex per grid step, so it is smoothed through its
    // edges' midpoints rather than fitted as a curve through the vertices.
    const traced = () => {
      for (const loop of frame.ink!) {
        const n = loop.length / 2;
        ctx.moveTo((loop[0]! + loop[2 * (n - 1)]!) / 2, (loop[1]! + loop[2 * (n - 1) + 1]!) / 2);
        for (let i = 0; i < n; i++) {
          const x = loop[2 * i]!;
          const y = loop[2 * i + 1]!;
          const nx = loop[2 * ((i + 1) % n)]!;
          const ny = loop[2 * ((i + 1) % n) + 1]!;
          ctx.quadraticCurveTo(x, y, (x + nx) / 2, (y + ny) / 2);
        }
        ctx.closePath();
      }
    };
    if (paint.paper) {
      ctx.fillStyle = paint.paper;
      ctx.beginPath();
      traced();
      ctx.fill();
    }
    const oneFill = oneFillCuts(frame);
    if (!oneFill) for (const eye of frame.eyes) clipOut(ctx, () => addEye(ctx, eye));
    ctx.beginPath();
    traced();
    if (oneFill) for (const eye of frame.eyes) addEye(ctx, eye);
    ctx.fillStyle = paint.ink;
    ctx.fill("evenodd");
    ctx.restore();
    return;
  }
  if (paint.paper) {
    ctx.fillStyle = paint.paper;
    ctx.beginPath();
    addBody(ctx, frame.body);
    ctx.fill();
  }
  const notch = frame.notch;
  if (notch) {
    clipOut(ctx, () => {
      ctx.moveTo(notch.x + notch.r, notch.y);
      ctx.arc(notch.x, notch.y, notch.r, 0, Math.PI * 2);
    });
  }
  const oneFill = oneFillCuts(frame);
  if (!oneFill) for (const eye of frame.eyes) clipOut(ctx, () => addEye(ctx, eye));
  ctx.beginPath();
  addBody(ctx, frame.body);
  if (oneFill) for (const eye of frame.eyes) addEye(ctx, eye);
  ctx.fillStyle = paint.ink;
  ctx.fill("evenodd");
  ctx.restore();
}

/** Draws a whole frame. */
export function drawFigure(ctx: Ctx2D, frame: Frame, paint: MascotPaint) {
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
  viewTransform(ctx, FIGURE_VIEW);
  drawBody(ctx, frame, paint);
  if (frame.notif) {
    ctx.fillStyle = paint.notification;
    ctx.beginPath();
    ctx.arc(frame.notif.x, frame.notif.y, frame.notif.r, 0, Math.PI * 2);
    ctx.fill();
  }
}

/** Every point that places what `drawFigure` paints, in figure units. */
function figureMarks(frame: Frame) {
  const marks = Array.from(frame.body);
  for (const { m, w, h } of frame.eyes) {
    const [a, b, c, d, x, y] = m;
    for (const [u, v] of [
      [w / 2, 0],
      [-w / 2, 0],
      [0, h / 2],
      [0, -h / 2],
    ] as const) {
      marks.push(a * u + c * v + x, b * u + d * v + y);
    }
  }
  for (const disc of [frame.notif, frame.notch]) if (disc) marks.push(disc.x, disc.y, disc.r);
  return marks;
}

const shapeOf = (frame: Frame) => `${frame.eyes.length}${+!!frame.notif}${+!!frame.notch}`;

/**
 * Wraps `draw`, for a figure canvas `width` device pixels wide on a display of
 * pixel ratio `ratio`, to skip frames that move no point half a CSS pixel (one
 * device pixel at most). Slow drift moves less than that most frames.
 */
export function skipStillFrames(draw: (frame: Frame) => void, width: number, ratio: number) {
  const limit = (Math.min(1, ratio / 2) * FIGURE_VIEW.width) / width;
  let shown: { shape: string; marks: number[] } | null = null;
  return (frame: Frame) => {
    const shape = shapeOf(frame);
    const marks = figureMarks(frame);
    const still =
      shown?.shape === shape &&
      marks.every((value, i) => Math.abs(value - (shown?.marks[i] ?? value)) < limit);
    if (still) return;
    shown = { shape, marks };
    draw(frame);
  };
}

/**
 * The eyes sit in the top bar, where each commit re-rasterises the grid behind
 * them: ~57 points of one core at 60 fps, for motion under half a CSS pixel.
 */
const EYES_FPS = 10;
const EYES_MIN_MOVE = 0.25;

/** Every number that places an eye, in figure units. */
function eyeMarks(frame: Frame) {
  const marks: number[] = [];
  for (const eye of frame.eyes) {
    marks.push(...eye.m, eye.w, eye.h, eye.alpha);
  }
  return marks;
}

/**
 * Wraps `draw` for an eyes canvas `width` device pixels wide on a display of
 * pixel ratio `ratio`, to paint at most `EYES_FPS` times a second and to skip
 * paints that move no eye `EYES_MIN_MOVE` CSS pixels since the last one.
 */
export function skipEyesFrames(
  draw: (frame: Frame) => void,
  width: number,
  ratio: number,
  clock: () => number = () => performance.now(),
) {
  const period = 1000 / EYES_FPS;
  const perPixel = (EYES_VIEW.width * ratio) / width;
  let last = -Infinity;
  let shown: number[] | null = null;
  return (frame: Frame) => {
    const now = clock();
    if (now - last < period) return;
    const marks = eyeMarks(frame);
    const still =
      shown !== null &&
      marks.length === shown.length &&
      marks.every((value, i) => Math.abs(value - shown![i]!) < EYES_MIN_MOVE * perPixel);
    if (still) return;
    last = now;
    shown = marks;
    draw(frame);
  };
}

/** Draws the eyes alone, filled with `ink`, for the search field. */
export function drawEyes(ctx: Ctx2D, frame: Frame, ink: string) {
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
  viewTransform(ctx, eyesView(frame));
  ctx.fillStyle = ink;
  for (const eye of frame.eyes) {
    ctx.globalAlpha = eye.alpha;
    ctx.beginPath();
    addEye(ctx, eye);
    ctx.fill();
  }
  ctx.globalAlpha = 1;
}
