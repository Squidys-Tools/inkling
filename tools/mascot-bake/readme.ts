// One source of truth for the README: the same `calm` film the sidebar plays,
// exported as a static SVG still and an animated GIF. Replaces the hand-kept
// SMIL loop (73.7 KB) and the four separate SVG files.
//   bun tools/mascot-bake/readme.ts [outDir]
import { createCanvas } from "@napi-rs/canvas";
import { execFileSync } from "node:child_process";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { FILMS } from "../../apps/renderer/src/mascot/film/catalog.ts";
import { frameAt } from "../../apps/renderer/src/mascot/film/render.ts";
import { renderFilmPng } from "./frame.ts";

const OUT = process.argv[2] ?? "/tmp/readme";
const INK = "#1a1a1a";
const PAPER = "#faf9f6";

function still() {
  const film = FILMS.find((f) => f.id === "calm")!;
  const body = frameAt(film, film.state, film.expression, 0);
  const eyes = body.eyes
    .map((eye) => {
      const [a = 1, b = 0, c = 0, d = 1, e = 0, f = 0] = eye.matrix
        .slice(7, -1)
        .split(",")
        .map(Number);
      return `<path transform="matrix(${a},${b},${c},${d},${e},${f})" d="${eye.d}"/>`;
    })
    .join("");
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="-158 -158 316 316" width="200" height="200" role="img" aria-label="inkling"><g fill="${INK}" fill-rule="evenodd"><path d="${body.bodyPath}"/>${eyes}</g></svg>`;
}

function gif(dir: string) {
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  const frames = 48;
  for (let i = 0; i < frames; i++) {
    const canvas = createCanvas(200, 200);
    const ctx = canvas.getContext("2d");
    ctx.fillStyle = PAPER;
    ctx.fillRect(0, 0, 200, 200);
    ctx.drawImage(renderFilmPng("calm", (i / frames) * 4, 200), 0, 0);
    writeFileSync(join(dir, `${String(i).padStart(3, "0")}.png`), canvas.toBuffer("image/png"));
  }
  const out = join(OUT, "inkling-splash-loop.gif");
  execFileSync("ffmpeg", [
    "-y",
    "-loglevel",
    "error",
    "-framerate",
    "12",
    "-i",
    join(dir, "%03d.png"),
    "-vf",
    "split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4",
    "-loop",
    "0",
    out,
  ]);
  return out;
}

mkdirSync(OUT, { recursive: true });
const svg = still();
writeFileSync(join(OUT, "inkling-splash-still.svg"), svg);
const gifPath = gif(join(OUT, "frames"));
console.log(`still ${(svg.length / 1024).toFixed(1)}KB  gif ${gifPath}`);
