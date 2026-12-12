// Frame strips for a human review: every state and both extremes, at the
// sidebar's 40 px and at hero size, on paper and on the sidebar's dark surface.
//   bun tools/mascot-bake/renders.ts /tmp/renders/INKL-66
import { createCanvas } from "@napi-rs/canvas";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { renderFilmPng } from "./frame.ts";

const PAPER = "#faf9f6";
const SIDEBAR = "#0c0b0a";
const INK_DARK = "#1a1a1a";
const INK_LIGHT = "#e5ddd2";

const FILMS: { id: string; seconds: number; frames: number }[] = [
  { id: "calm", seconds: 4, frames: 12 },
  { id: "busy", seconds: 2.6, frames: 10 },
  { id: "sad", seconds: 4.4, frames: 12 },
  { id: "still", seconds: 1, frames: 2 },
  { id: "welcome", seconds: 24.8, frames: 12 },
  { id: "hero", seconds: 8, frames: 12 },
  { id: "attentive", seconds: 8, frames: 8 },
  { id: "curious", seconds: 8, frames: 8 },
  { id: "wink", seconds: 8, frames: 8 },
  { id: "explosion", seconds: 3.4, frames: 14 },
  { id: "droopy", seconds: 4.6, frames: 12 },
  { id: "tide", seconds: 7.4, frames: 12 },
];

/** Hero-size strip for every film, after the brief's "strips for each state". */
function strip(film: (typeof FILMS)[number], size: number, bg: string, ink: string) {
  const gap = Math.max(2, Math.round(size * 0.04));
  const canvas = createCanvas(film.frames * (size + gap) + gap, size + gap * 2);
  const ctx = canvas.getContext("2d");
  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  for (let i = 0; i < film.frames; i++) {
    const t = (i / film.frames) * film.seconds;
    const frame = renderFilmPng(film.id, t, size, ink);
    ctx.drawImage(frame, gap + i * (size + gap), gap);
  }
  return canvas;
}

function pair(film: (typeof FILMS)[number], dir: string) {
  const hero = strip(film, 320, PAPER, INK_DARK);
  writeFileSync(join(dir, `${film.id}-320-paper.png`), hero.toBuffer("image/png"));
  const small = strip(film, 40, SIDEBAR, INK_LIGHT);
  writeFileSync(join(dir, `${film.id}-40-sidebar.png`), small.toBuffer("image/png"));
  const smallPaper = strip(film, 40, PAPER, INK_DARK);
  writeFileSync(join(dir, `${film.id}-40-paper.png`), smallPaper.toBuffer("image/png"));
}

const dir = process.argv[2] ?? "/tmp/renders/INKL-66";
mkdirSync(dir, { recursive: true });
for (const film of FILMS) pair(film, dir);
console.log(`wrote ${FILMS.length * 3} strips to ${dir}`);
