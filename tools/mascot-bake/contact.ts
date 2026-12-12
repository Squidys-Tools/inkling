// Contact sheet: the film renderer against the shipped engine, frame for frame,
// on paper. `bun tools/mascot-bake/contact.ts out.png`.
import { createCanvas, Path2D } from "@napi-rs/canvas";
// draw.ts expects the browser global; the baker supplies it.
(globalThis as { Path2D?: unknown }).Path2D ??= Path2D;
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { drawFigure } from "../../apps/renderer/src/mascot/draw.ts";
import { FILMS } from "../../apps/renderer/src/mascot/film/catalog.ts";
import {
  frameAt,
  renderFrame,
  type Ctx,
  type Surface,
} from "../../apps/renderer/src/mascot/film/render.ts";
import { evaluate } from "../../apps/renderer/src/mascot/film/timeline.ts";
import { PAINT, makeSurface, path } from "./frame.ts";

const PAPER = "#faf9f6";

/** The shipped pipeline, same frame: engine -> drawFigure onto an offscreen layer. */
function referenceFrame(size: number, t: number, state: string, expression: string, bodyAlpha = 1) {
  const film = FILMS[0]!;
  const frame = frameAt(
    { ...film, state: state as never, expression },
    state as never,
    expression,
    t,
  );
  frame.bodyAlpha = bodyAlpha;
  const canvas = createCanvas(size, size);
  const ctx = canvas.getContext("2d") as unknown as Ctx;
  const layerCanvas = createCanvas(size, size);
  const layer = layerCanvas as unknown as OffscreenCanvas;
  ctx.fillStyle = PAPER;
  ctx.fillRect(0, 0, size, size);
  drawFigure(ctx as never, layer, frame, {
    ink: PAINT.ink,
    paper: PAPER,
    notification: PAINT.notification,
  });
  return canvas;
}

function filmFrame(size: number, id: string, t: number) {
  const film = FILMS.find((f) => f.id === id)!;
  const frame = evaluate(film, t);
  const canvas = createCanvas(size, size);
  const ctx = canvas.getContext("2d") as unknown as Ctx;
  ctx.fillStyle = PAPER;
  ctx.fillRect(0, 0, size, size);
  const paper: Surface = makeSurface(size, size);
  renderFrame(
    ctx,
    film,
    frame,
    frame.params,
    { ...PAINT, paper: null },
    (w, h) => makeSurface(w, h),
    path,
    1,
  );
  void paper;
  return canvas;
}

const CASES: { film: string; ref: [string, string]; times: number[] }[] = [
  { film: "calm", ref: ["inkling-drift", "neutre"], times: [0.4, 1.6, 2.8] },
  { film: "busy", ref: ["notify", "neutre"], times: [0.6, 1.3] },
  { film: "sad", ref: ["idle", "triste"], times: [1.2, 2.6] },
  { film: "droopy", ref: ["idle", "triste"], times: [1.6, 3.0] },
  { film: "explosion", ref: ["inkling-drift", "neutre"], times: [0.15, 0.6, 1.2, 2.4] },
  { film: "tide", ref: ["inkling-drift-faced", "appraising"], times: [0.5, 2.0, 3.7] },
];

const CELL = 220;
const pad = 8;

export function contactSheet() {
  const rows = CASES.map((c) => 1 + c.times.length);
  const cols = Math.max(...rows);
  const width = cols * (CELL + pad) + pad;
  const height = CASES.length * (CELL + pad) + pad;
  const sheet = createCanvas(width, height);
  const sctx = sheet.getContext("2d") as unknown as Ctx;
  sctx.fillStyle = "#ffffff";
  sctx.fillRect(0, 0, width, height);
  let y = pad;
  for (const c of CASES) {
    let x = pad;
    const ref = referenceFrame(CELL, c.times[0]!, c.ref[0], c.ref[1]);
    sctx.drawImage(ref as never, x, y);
    x += CELL + pad;
    for (const t of c.times) {
      const film = filmFrame(CELL, c.film, t);
      sctx.drawImage(film as never, x, y);
      x += CELL + pad;
    }
    y += CELL + pad;
  }
  return sheet;
}

if (import.meta.main) {
  const out = process.argv[2] ?? "/tmp/mascot/contact.png";
  mkdirSync(dirname(out), { recursive: true });
  writeFileSync(out, contactSheet().toBuffer("image/png"));
  console.log(`wrote ${out}`);
}
