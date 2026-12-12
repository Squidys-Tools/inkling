// Paints one film frame. The body is rendered to a scratch surface, then warped
// in image space by the film's parameters, so droop and explosions are authored
// as keyframes instead of new silhouettes. Runs unchanged in the browser and in
// the baker (@napi-rs/canvas): the caller supplies the scratch surface.

import { BotEngine, type BotFrame } from "../bot/engine";
import { DEMI_VIEWBOX } from "../bot/repere";
import { SHAPE_BY_ID } from "../bot/skins";
import type { StateId } from "../bot/states";
import { faceFor } from "./faces";
import type { Film, FilmFrame, Params } from "./timeline";

export type Ctx = {
  canvas: { width: number; height: number };
  setTransform(a: number, b: number, c: number, d: number, e: number, f: number): void;
  save(): void;
  restore(): void;
  clearRect(x: number, y: number, w: number, h: number): void;
  fill(path?: Path2DInstance | Path2D): void;
  fillRect(x: number, y: number, w: number, h: number): void;
  drawImage(image: never, ...args: number[]): void;
  beginPath(): void;
  moveTo(x: number, y: number): void;
  lineTo(x: number, y: number): void;
  closePath(): void;
  arc(x: number, y: number, r: number, start: number, end: number): void;
  ellipse(x: number, y: number, rx: number, ry: number, rot: number, a: number, b: number): void;
  clip(): void;
  transform(a: number, b: number, c: number, d: number, e: number, f: number): void;
  translate(x: number, y: number): void;
  rotate(a: number): void;
  scale(x: number, y: number): void;
  globalAlpha: number;
  globalCompositeOperation: string;
  fillStyle: string | CanvasGradient;
  strokeStyle: string | CanvasGradient;
  lineWidth: number;
  lineCap: string;
};

type Path2DInstance = { __path2d: true };

export type Surface = { ctx: Ctx; canvas: unknown };
export type SurfaceFactory = (width: number, height: number) => Surface;
/** `Path2D` in a browser, `new Path2D(d)` from @napi-rs/canvas in the baker. */
export type MakePath = (d: string) => never;

export interface Paint {
  ink: string;
  paper: string | null;
  notification: string;
}

const VIEW = DEMI_VIEWBOX * 2;
const RAYON = 100;

function viewTransform(ctx: Ctx, size: number) {
  const scale = ctx.canvas.width / (size * VIEW);
  ctx.setTransform(scale, 0, 0, scale, DEMI_VIEWBOX * size * scale, DEMI_VIEWBOX * size * scale);
}

/** All the shots (state / expression changes) at or before `t`, replayed in order. */
export function frameAt(
  film: Film,
  state: StateId,
  expression: string,
  t: number,
  look?: { yaw: number; pitch: number },
): BotFrame {
  const engine = new BotEngine(
    RAYON,
    film.state,
    SHAPE_BY_ID.get("inkling-splash")?.radii ?? null,
    faceFor(film.expression),
  );
  const shots: { t: number; state?: StateId; expression?: string }[] = [];
  for (const track of film.tracks) {
    if (track.target !== "state" && track.target !== "expression") continue;
    for (const key of track.keys) {
      if (key.t > t) break;
      shots.push({ t: key.t, [track.target]: key.value } as never);
    }
  }
  shots.sort((a, b) => a.t - b.t);
  for (const shot of shots) {
    if (shot.state) engine.setState(shot.state, shot.t);
    if (shot.expression) engine.setExpression(faceFor(String(shot.expression)), shot.t);
  }
  // Before the first shot key the track's head value applies, so set it here.
  void state;
  engine.setExpression(faceFor(expression), -1);
  if (look) engine.setLook({ yaw: look.yaw, pitch: look.pitch, mix: 1, wander: 0.35 }, -10);
  return engine.sample(t);
}

/** Ink of the body only, eyes and notch cut out, on a transparent surface. */
function paintBody(layer: Ctx, frame: BotFrame, paint: Paint, size: number, path: MakePath) {
  viewTransform(layer, size);
  layer.clearRect(-DEMI_VIEWBOX, -DEMI_VIEWBOX, VIEW, VIEW);
  const body = path(frame.bodyPath);
  layer.fillStyle = paint.ink;
  layer.fill(body);
  layer.globalCompositeOperation = "destination-out";
  for (const eye of frame.eyes) {
    layer.save();
    const [a = 1, b = 0, c = 0, d = 1, e = 0, f = 0] = eye.matrix
      .slice(7, -1)
      .split(",")
      .map(Number);
    layer.transform(a, b, c, d, e, f);
    layer.globalAlpha = eye.alpha;
    layer.fill(path(eye.d));
    layer.restore();
  }
  if (frame.notch) {
    layer.beginPath();
    layer.arc(frame.notch.x, frame.notch.y, frame.notch.r, 0, Math.PI * 2);
    layer.fill();
  }
  layer.globalCompositeOperation = "source-over";
  layer.globalAlpha = 1;
}

/** Row-band warp: sag pulls rows down, overhang widens the base, lean shears the top. */
function warpDroop(ctx: Ctx, layer: Surface, size: number, params: Params) {
  const { sag, overhang, lean, drip } = params;
  const width = ctx.canvas.width;
  const height = ctx.canvas.height;
  const maxSag = 0.24 * height * sag;
  if (sag < 0.002 && Math.abs(overhang) < 0.002 && Math.abs(lean) < 0.002 && drip < 0.002) {
    ctx.drawImage(layer.canvas as never, 0, 0);
    return;
  }
  // The figure shrinks as it sags, so the overhang stays inside its own box.
  const fit = 1 / (1 + 0.3 * sag);
  const lift = sag * 0.045 * height;
  for (let y = 0; y < height; y++) {
    const u = y / height; // 0 at the top, 1 at the bottom
    const drop = maxSag * u * u;
    const spread = 1 + overhang * 0.5 * (u - 0.35);
    const dx = lean * 0.12 * width * (1 - u) * (1 - u);
    const destY = (y - height * 0.5) * fit + height * 0.5 - lift + drop;
    if (destY > height) continue;
    const half = width * 0.5 * fit * spread;
    ctx.drawImage(
      layer.canvas as never,
      0,
      y,
      width,
      1,
      width / 2 - half + dx,
      destY,
      half * 2,
      1.6 * fit,
    );
  }
  if (overhang > 0.02 || drip > 0.02) paintPuddle(ctx, params);
  if (drip > 0.002) paintDrips(ctx, size, params);
}

/** The ink spreading where it meets the floor, under an overhanging base. */
function paintPuddle(ctx: Ctx, params: Params) {
  const { sag, overhang, drip } = params;
  const w = ctx.canvas.width;
  const h = ctx.canvas.height;
  const k = Math.max(0, Math.min(1, overhang * 0.7 + drip * 0.3));
  if (k <= 0.02) return;
  const cx = w * 0.5 + (params.lean ?? 0) * w * 0.04;
  const cy = h * (0.5 + 0.2 * sag + 0.15);
  ctx.save();
  // Soft edge: stacked ellipses that grow and fade, so the ink thins out
  // rather than ending on a hard line the way a single ellipse does.
  for (let i = 0; i < 5; i++) {
    ctx.globalAlpha = 0.28 - i * 0.045;
    ctx.beginPath();
    ctx.ellipse(
      cx,
      cy + i * h * 0.004,
      w * (0.2 + 0.1 * k + i * 0.022),
      h * (0.03 + 0.02 * k + i * 0.008),
      0,
      0,
      Math.PI * 2,
    );
    ctx.fill();
  }
  ctx.restore();
}

/** Teardrops hanging off the base: the body overhangs itself as the ink gives way. */
function paintDrips(ctx: Ctx, size: number, params: Params) {
  const { drip, sag } = params;
  const w = ctx.canvas.width;
  const h = ctx.canvas.height;
  const base = h * (0.5 + 0.19 * sag + 0.12);
  const spots = [
    { x: 0.42, r: 0.026, at: 0.0 },
    { x: 0.56, r: 0.016, at: 0.3 },
    { x: 0.49, r: 0.04, at: 0.5 },
    { x: 0.62, r: 0.012, at: 0.75 },
  ];
  for (const spot of spots) {
    const grow = Math.min(1, Math.max(0, (drip - spot.at) / 0.45));
    if (grow <= 0) continue;
    const r = spot.r * w * (0.4 + 0.6 * grow);
    const cx = spot.x * w + Math.sin(drip * 9 + spot.at * 7) * w * 0.006;
    const cy = Math.min(h * 0.94 - r, base + r * 0.3 + drip * h * 0.05 * Math.sin(spot.at * 11));
    ctx.save();
    ctx.beginPath();
    ctx.ellipse(cx, cy, r, r * (1.3 + 0.5 * grow), 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }
  void size;
}

const FRAGMENTS = 13;

/** Cuts the body into wedges and throws them outward, then reassembles. */
function warpBurst(ctx: Ctx, layer: Surface, params: Params) {
  const { burst, scatter, spin } = params;
  if (burst < 0.06 && scatter < 0.06) {
    ctx.drawImage(layer.canvas as never, 0, 0);
    return;
  }
  const w = ctx.canvas.width;
  const h = ctx.canvas.height;
  const cx = w / 2;
  const cy = h / 2;
  const reach = w * 0.3;
  for (let i = 0; i < FRAGMENTS; i++) {
    const angle = (i / FRAGMENTS) * Math.PI * 2 + 0.3;
    const next = ((i + 1) / FRAGMENTS) * Math.PI * 2 + 0.3;
    const wobble = Math.sin(i * 2.399) * 0.5 + 0.5;
    const dist = burst * reach * (0.55 + 0.65 * wobble) + scatter * reach * 0.18 * wobble;
    const rot = spin * (wobble - 0.5) * 2.4;
    const mid = (angle + next) / 2;
    // Each shard is split about its own centre of mass, not the figure's, so
    // the pieces separate instead of staying joined at a starburst point.
    const mx = cx + Math.cos(mid) * w * 0.32;
    const my = cy + Math.sin(mid) * w * 0.32;
    ctx.save();
    ctx.globalAlpha = 1 - burst * 0.4;
    ctx.beginPath();
    ctx.moveTo(cx, cy);
    ctx.arc(cx, cy, w, angle, next);
    ctx.closePath();
    ctx.clip();
    ctx.translate(mx + Math.cos(mid) * dist, my + Math.sin(mid) * dist);
    ctx.rotate(rot);
    ctx.scale(1 - burst * 0.12, 1 - burst * 0.12);
    ctx.translate(-mx, -my);
    ctx.drawImage(layer.canvas as never, 0, 0);
    ctx.restore();
  }
  if (scatter > 0.002) {
    for (let i = 0; i < 18; i++) {
      const angle = (i / 18) * Math.PI * 2 + 1.1;
      const wobble = Math.sin(i * 1.93) * 0.5 + 0.5;
      const dist = burst * reach * (0.3 + 0.9 * wobble) + scatter * reach * 0.2 * wobble;
      const r = w * (0.006 + 0.012 * wobble) * (0.3 + scatter);
      ctx.save();
      ctx.globalAlpha = Math.min(1, scatter * 1.4);
      ctx.beginPath();
      ctx.arc(cx + Math.cos(angle) * dist, cy + Math.sin(angle) * dist, r, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }
  }
}

function drawDecor(ctx: Ctx, frame: BotFrame, paint: Paint, size: number, path: MakePath) {
  viewTransform(ctx, size);
  for (const dot of frame.dots) {
    ctx.globalAlpha = dot.opacity;
    ctx.fillStyle = dot.color ?? paint.ink;
    if (dot.d) {
      ctx.save();
      ctx.translate(dot.x, dot.y);
      ctx.rotate(((dot.rot ?? 0) * Math.PI) / 180);
      ctx.scale(RAYON, RAYON);
      ctx.fill(path(dot.d));
      ctx.restore();
    } else {
      ctx.beginPath();
      ctx.arc(dot.x, dot.y, dot.r, 0, Math.PI * 2);
      ctx.fill();
    }
  }
  ctx.globalAlpha = 1;
  if (frame.notif) {
    ctx.fillStyle = paint.notification;
    ctx.beginPath();
    ctx.arc(frame.notif.x, frame.notif.y, frame.notif.r, 0, Math.PI * 2);
    ctx.fill();
  }
}

/** Paints the whole figure. `size` is the viewBox scale (1 = [-158,158] mapped to the canvas). */
export function renderFrame(
  target: Ctx,
  film: Film,
  frame: FilmFrame,
  params: Params,
  paint: Paint,
  make: SurfaceFactory,
  path: MakePath,
  size = 1,
) {
  const body = frameAt(film, frame.state, frame.expression, frame.t, film.look);
  const layer = make(target.canvas.width, target.canvas.height);
  paintBody(layer.ctx, body, paint, size, path);
  target.setTransform(1, 0, 0, 1, 0, 0);
  target.clearRect(0, 0, target.canvas.width, target.canvas.height);
  target.fillStyle = paint.ink;
  if (params.burst > 0.002 || params.scatter > 0.002) warpBurst(target, layer, params);
  else warpDroop(target, layer, size, params);
  drawDecor(target, body, paint, size, path);
}

/** Eyes alone, filled ink, for the search field's crop. */
export function renderEyes(
  target: Ctx,
  film: Film,
  frame: FilmFrame,
  ink: string,
  size: number,
  view: { x: number; y: number; width: number; height: number },
  path: MakePath,
) {
  const body = frameAt(film, frame.state, frame.expression, frame.t, film.look);
  target.setTransform(1, 0, 0, 1, 0, 0);
  target.clearRect(0, 0, target.canvas.width, target.canvas.height);
  const scale = target.canvas.width / (view.width * size);
  target.setTransform(scale, 0, 0, scale, -view.x * size * scale, -view.y * size * scale);
  target.fillStyle = ink;
  for (const eye of body.eyes) {
    target.save();
    const [a = 1, b = 0, c = 0, d = 1, e = 0, f = 0] = eye.matrix
      .slice(7, -1)
      .split(",")
      .map(Number);
    target.transform(a, b, c, d, e, f);
    target.globalAlpha = eye.alpha;
    target.fill(path(eye.d));
    target.restore();
  }
  return body;
}
