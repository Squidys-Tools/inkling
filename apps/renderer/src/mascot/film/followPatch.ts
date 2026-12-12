// Loaded lazily, and only by surfaces whose eyes follow the pointer. It brings
// the engine with it (its own chunk), so the steady-state bundle never pays for
// a gaze it is not showing. The patch repaints only the eye window, and only
// while the pointer is over the figure.
import { frameAt, type Ctx } from "./render.ts";
import { FILM_BY_ID } from "./catalog.ts";
import { evaluate } from "./timeline.ts";

const VIEWBOX = 158;

const frameOf = (filmId: string, t: number, look?: { yaw: number; pitch: number }) => {
  const film = FILM_BY_ID.get(filmId)!;
  const frame = evaluate(film, t);
  return {
    film,
    frame,
    body: frameAt(film, frame.state, frame.expression, frame.t, look ?? film.look),
  };
};

/** The window the live eyes need: every eye box over the loop, padded. */
export function eyeWindow(filmId: string) {
  let left = Infinity;
  let right = -Infinity;
  let top = Infinity;
  let bottom = -Infinity;
  const samples = 24;
  for (let i = 0; i < samples; i++) {
    const { film, body } = frameOf(filmId, (i / samples) * FILM_BY_ID.get(filmId)!.duration);
    for (const eye of body.eyes) {
      left = Math.min(left, eye.bounds.left);
      right = Math.max(right, eye.bounds.right);
      top = Math.min(top, eye.bounds.top);
      bottom = Math.max(bottom, eye.bounds.bottom);
    }
    void film;
  }
  const pad = 24;
  return {
    x: left - pad,
    y: top - pad,
    width: right - left + pad * 2,
    height: bottom - top + pad * 2,
  };
}

export interface Patch {
  view: { x: number; y: number; width: number; height: number };
  draw(look: { yaw: number; pitch: number }, t: number): void;
  clear(): void;
}

/** A canvas that repaints the eye window: body ink, eyes cut where the look points. */
export function createPatch(
  canvas: HTMLCanvasElement,
  filmId: string,
  size: number,
  ink: string,
): Patch {
  const view = eyeWindow(filmId);
  const ratio = window.devicePixelRatio || 1;
  canvas.width = Math.round(view.width * size * ratio);
  canvas.height = Math.round(view.height * size * ratio);
  const ctx = canvas.getContext("2d") as unknown as Ctx;
  const path = (d: string) => new Path2D(d) as never;
  const box = { x: view.x, y: view.y, width: view.width, height: view.height };
  return {
    view: box,
    draw(look, t) {
      const { body } = frameOf(filmId, t, look);
      const scale = canvas.width / (VIEWBOX * 2 * size);
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      ctx.setTransform(scale, 0, 0, scale, VIEWBOX * size * scale, VIEWBOX * size * scale);
      ctx.fillStyle = ink;
      ctx.fill(path(body.bodyPath));
      ctx.globalCompositeOperation = "destination-out";
      for (const eye of body.eyes) {
        ctx.save();
        const [a = 1, b = 0, c = 0, d = 1, e = 0, f = 0] = eye.matrix
          .slice(7, -1)
          .split(",")
          .map(Number);
        ctx.transform(a, b, c, d, e, f);
        ctx.globalAlpha = eye.alpha;
        ctx.fill(path(eye.d));
        ctx.restore();
      }
      ctx.globalCompositeOperation = "source-over";
      void t;
    },
    clear() {
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, canvas.width, canvas.height);
    },
  };
}
