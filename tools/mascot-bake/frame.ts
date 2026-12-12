// Renders one film frame to a PNG with @napi-rs/canvas, the same painter the
// browser runs. Used by the baker and to eyeball a change quickly:
//   bun tools/mascot-bake/frame.ts calm 1.2 320 out.png
import { createCanvas, Path2D } from "@napi-rs/canvas";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { FILMS } from "../../apps/renderer/src/mascot/film/catalog.ts";
import {
  renderFrame,
  type Ctx,
  type Surface,
  type SurfaceFactory,
} from "../../apps/renderer/src/mascot/film/render.ts";
import { evaluate } from "../../apps/renderer/src/mascot/film/timeline.ts";

export const path = ((d: string) => new Path2D(d)) as unknown as (d: string) => never;

export const PAINT = { ink: "#1a1a1a", paper: null, notification: "#3b93f0" };

export const makeSurface: SurfaceFactory = (width, height) => {
  const canvas = createCanvas(width, height);
  return { canvas, ctx: canvas.getContext("2d") as unknown as Ctx } satisfies Surface;
};

export function renderFilmPng(id: string, t: number, size: number, ink = "#1a1a1a") {
  const film = FILMS.find((f) => f.id === id);
  if (!film) throw new Error(`no film ${id}`);
  const frame = evaluate(film, t);
  const ctx = createCanvas(size, size).getContext("2d") as unknown as Ctx;
  renderFrame(ctx, film, frame, frame.params, { ...PAINT, ink }, makeSurface, path, 1);
  const canvas = createCanvas(size, size);
  const octx = canvas.getContext("2d") as unknown as Ctx;
  const paper = process.env.PAPER;
  if (paper) {
    octx.fillStyle = paper;
    octx.fillRect(0, 0, size, size);
    octx.drawImage(ctx.canvas as never, 0, 0);
  } else {
    octx.drawImage(ctx.canvas as never, 0, 0);
  }
  return canvas;
}

if (import.meta.main) {
  const [id = "calm", t = "1.2", size = "320", out = "/tmp/frame.png"] = process.argv.slice(2);
  const canvas = renderFilmPng(id, Number(t), Number(size));
  mkdirSync(dirname(out), { recursive: true });
  writeFileSync(out, canvas.toBuffer("image/png"));
  console.log(`wrote ${out}`);
}
