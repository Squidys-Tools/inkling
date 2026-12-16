/* oxlint-disable unicorn/no-array-fill-with-reference-type -- every fill here is CanvasRenderingContext2D.fill, not Array.fill. */
import type { BotFrame } from "./bot/engine";
import { DEMI_VIEWBOX, RAYON } from "./bot/repere";
import { eachClosedCubic } from "./bot/shape";
import { mixHex } from "./bot/skins";

/** The part of the engine's coordinate space a canvas shows. */
type View = { x: number; y: number; width: number; height: number };

/** Room for every state's motion, the orbit rings included. */
const FIGURE_VIEW: View = {
  x: -DEMI_VIEWBOX,
  y: -DEMI_VIEWBOX,
  width: DEMI_VIEWBOX * 2,
  height: DEMI_VIEWBOX * 2,
};

/** The search field's smallest crop of the eyes; it also sets that canvas's proportions. */
export const EYES_VIEW: View = { x: -14, y: -88, width: 78, height: 80 };

/**
 * The search field's crop: the pair centred and grown to hold both eyes. Only
 * drift keeps the face near `EYES_VIEW`; notify, idle and sway move it far
 * outside, so a fixed crop would lose the eyes while jobs run.
 */
export function eyesView(frame: BotFrame): View {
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

/** Hex colors: dots fade toward the paper by mixing channels. `paper: null` leaves the eyes see-through. */
type MascotPaint = { ink: string; paper: string | null; notification: string };

type Context = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;

function viewTransform(ctx: Context, view: View) {
  const scale = ctx.canvas.width / view.width;
  ctx.setTransform(scale, 0, 0, scale, -view.x * scale, -view.y * scale);
}

/** Adds an eye's capsule, under its transform, to the path being built. */
function addEye(ctx: Context, eye: BotFrame["eyes"][number]) {
  const hw = Math.max(eye.w, 0.01) / 2;
  const hh = Math.max(eye.h, 0.01) / 2;
  const r = Math.min(hw, hh);
  ctx.save();
  ctx.transform(...eye.transform);
  ctx.moveTo(-hw, -hh + r);
  ctx.arc(-hw + r, -hh + r, r, Math.PI, Math.PI * 1.5);
  ctx.arc(hw - r, -hh + r, r, Math.PI * 1.5, Math.PI * 2);
  ctx.arc(hw - r, hh - r, r, 0, Math.PI / 2);
  ctx.arc(-hw + r, hh - r, r, Math.PI / 2, Math.PI);
  ctx.closePath();
  ctx.restore();
}

function fillEyes(ctx: Context, frame: BotFrame) {
  for (const eye of frame.eyes) {
    ctx.globalAlpha = eye.alpha;
    ctx.beginPath();
    addEye(ctx, eye);
    ctx.fill();
  }
  ctx.globalAlpha = 1;
}

function addBody(ctx: Context, frame: BotFrame) {
  const xy = frame.bodyPoints;
  if (xy.length < 6) return;
  ctx.moveTo(Math.round(xy[0]! * 100) / 100, Math.round(xy[1]! * 100) / 100);
  eachClosedCubic(xy, (c1x, c1y, c2x, c2y, x, y) => ctx.bezierCurveTo(c1x, c1y, c2x, c2y, x, y));
  ctx.closePath();
}

/** Whether (x, y) is inside the outline's polygon of points. */
function insideRing(xy: Float64Array, x: number, y: number) {
  let inside = false;
  const n = xy.length / 2;
  for (let i = 0, j = n - 1; i < n; j = i++) {
    const xi = xy[2 * i]!;
    const yi = xy[2 * i + 1]!;
    const xj = xy[2 * j]!;
    const yj = xy[2 * j + 1]!;
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}

/**
 * Whether one fill can stand in for the layer: the even-odd rule cuts opaque eyes
 * that lie wholly inside the body exactly as `destination-out` does. A fading
 * eye or body, or an eye past the edge (orbit, sleep), still takes the layer.
 */
function oneFill(frame: BotFrame, paint: MascotPaint) {
  if (paint.paper && frame.bodyAlpha < 0.999) return false;
  for (const eye of frame.eyes) {
    if (eye.alpha < 0.999) return false;
    const { left, top, right, bottom } = eye.bounds;
    for (const [x, y] of [
      [left, top],
      [right, top],
      [left, bottom],
      [right, bottom],
    ] as const) {
      if (!insideRing(frame.bodyPoints, x, y)) return false;
    }
  }
  return true;
}

/**
 * The body without the layer: paper under the whole outline, then the ink with
 * the eyes as even-odd holes. The notch is cut from the ink by a clip instead,
 * because it reaches past the edge, where even-odd would paint it in ink.
 */
function fillBody(ctx: CanvasRenderingContext2D, frame: BotFrame, paint: MascotPaint) {
  ctx.save();
  ctx.globalAlpha = frame.bodyAlpha;
  if (paint.paper) {
    ctx.fillStyle = paint.paper;
    ctx.beginPath();
    addBody(ctx, frame);
    ctx.fill();
  }
  if (frame.notch) {
    const { x, y, r } = frame.notch;
    ctx.beginPath();
    // Far wider than any view, so the clip only ever takes the notch away.
    ctx.rect(-DEMI_VIEWBOX * 8, -DEMI_VIEWBOX * 8, DEMI_VIEWBOX * 16, DEMI_VIEWBOX * 16);
    ctx.moveTo(x + r, y);
    ctx.arc(x, y, r, 0, Math.PI * 2);
    ctx.clip("evenodd");
  }
  ctx.beginPath();
  addBody(ctx, frame);
  for (const eye of frame.eyes) addEye(ctx, eye);
  ctx.fillStyle = paint.ink;
  ctx.fill("evenodd");
  ctx.restore();
}

function drawBody(
  ctx: CanvasRenderingContext2D,
  layer: () => OffscreenCanvas,
  frame: BotFrame,
  paint: MascotPaint,
) {
  if (oneFill(frame, paint)) {
    fillBody(ctx, frame, paint);
    return;
  }
  const canvas = layer();
  const lctx = canvas.getContext("2d");
  if (!lctx) return;
  lctx.setTransform(1, 0, 0, 1, 0, 0);
  lctx.clearRect(0, 0, canvas.width, canvas.height);
  lctx.setTransform(ctx.getTransform());
  lctx.globalCompositeOperation = "source-over";
  lctx.globalAlpha = 1;
  lctx.fillStyle = paint.ink;
  lctx.beginPath();
  addBody(lctx, frame);
  lctx.fill();
  lctx.globalCompositeOperation = "destination-out";
  fillEyes(lctx, frame);
  if (frame.notch) {
    lctx.beginPath();
    lctx.arc(frame.notch.x, frame.notch.y, frame.notch.r, 0, Math.PI * 2);
    lctx.fill();
  }
  if (paint.paper) {
    lctx.globalCompositeOperation = "destination-over";
    lctx.fillStyle = paint.paper;
    lctx.beginPath();
    addBody(lctx, frame);
    lctx.fill();
  }
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.globalAlpha = frame.bodyAlpha;
  ctx.drawImage(canvas, 0, 0);
  ctx.restore();
}

function drawDots(ctx: CanvasRenderingContext2D, frame: BotFrame, paint: MascotPaint) {
  for (const dot of frame.dots) {
    ctx.globalAlpha = dot.opacity;
    ctx.fillStyle =
      dot.color ??
      (dot.depth === undefined
        ? paint.ink
        : mixHex(paint.paper ?? paint.ink, paint.ink, dot.depth));
    if (dot.d) {
      ctx.save();
      ctx.translate(dot.x, dot.y);
      ctx.rotate(((dot.rot ?? 0) * Math.PI) / 180);
      ctx.scale(RAYON, RAYON);
      ctx.fill(new Path2D(dot.d));
      ctx.restore();
    } else {
      ctx.beginPath();
      ctx.arc(dot.x, dot.y, dot.r, 0, Math.PI * 2);
      ctx.fill();
    }
  }
  ctx.globalAlpha = 1;
}

function strokeArcs(ctx: CanvasRenderingContext2D, frame: BotFrame, side: "back" | "front") {
  ctx.lineCap = "round";
  for (const arc of frame.arcs) {
    const { x1, y1, x2, y2, stops } = arc.grad;
    const gradient = ctx.createLinearGradient(x1, y1, x2, y2);
    for (const [i, stop] of stops.entries())
      gradient.addColorStop(i / Math.max(1, stops.length - 1), stop);
    ctx.globalAlpha = arc.opacity;
    ctx.strokeStyle = gradient;
    ctx.lineWidth = arc.width;
    ctx.stroke(new Path2D(arc[side]));
  }
  ctx.globalAlpha = 1;
}

/** Draws a whole frame. `layer` gives a canvas of the same size, for the frames that need one. */
export function drawFigure(
  ctx: CanvasRenderingContext2D,
  layer: () => OffscreenCanvas,
  frame: BotFrame,
  paint: MascotPaint,
) {
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
  viewTransform(ctx, FIGURE_VIEW);
  strokeArcs(ctx, frame, "back");
  if (frame.dotsBehind) drawDots(ctx, frame, paint);
  drawBody(ctx, layer, frame, paint);
  if (!frame.dotsBehind) drawDots(ctx, frame, paint);
  if (frame.notif) {
    ctx.fillStyle = paint.notification;
    ctx.beginPath();
    ctx.arc(frame.notif.x, frame.notif.y, frame.notif.r, 0, Math.PI * 2);
    ctx.fill();
  }
  strokeArcs(ctx, frame, "front");
}

/** Draws the eyes alone, filled with `ink`, for the search field. */
export function drawEyes(ctx: CanvasRenderingContext2D, frame: BotFrame, ink: string) {
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
  viewTransform(ctx, eyesView(frame));
  ctx.fillStyle = ink;
  fillEyes(ctx, frame);
}
