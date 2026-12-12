// Bakes every film into what each surface plays: a WebP strip for small figures
// (a CSS `steps()` transform, no JS frames) and an alpha VP9 video for large ones.
// `bun tools/mascot-bake/bake.ts [--png-only]`.
import { execFileSync } from "node:child_process";
import { mkdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import sharp from "sharp";
import { FILMS } from "../../apps/renderer/src/mascot/film/catalog.ts";
import { createCanvas } from "@napi-rs/canvas";
import { renderFilmPng } from "./frame.ts";
import { renderEyes } from "../../apps/renderer/src/mascot/film/render.ts";
import { evaluate } from "../../apps/renderer/src/mascot/film/timeline.ts";
import type { Ctx } from "../../apps/renderer/src/mascot/film/render.ts";
import { path } from "./frame.ts";
import { eyeWindow } from "../../apps/renderer/src/mascot/film/followPatch.ts";

const ROOT = join(import.meta.dir, "../..");
const OUT = join(ROOT, "apps/renderer/src/mascot/film/generated");
const TMP = "/tmp/mascot-bake";

type Spec = {
  film: string;
  kind: "sprite" | "video" | "eyes";
  box: number;
  fps: number;
  seconds?: number;
  id?: string;
  tone?: "light";
};
const LIGHT = "#e5ddd2";

const SPECS: Spec[] = [
  { film: "calm", kind: "sprite", box: 96, fps: 20, seconds: 4 },
  { film: "calm", kind: "sprite", box: 96, fps: 20, seconds: 4, id: "calm", tone: "light" },
  { film: "busy", kind: "sprite", box: 96, fps: 20, seconds: 2.6 },
  { film: "busy", kind: "sprite", box: 96, fps: 20, seconds: 2.6, id: "busy", tone: "light" },
  { film: "sad", kind: "sprite", box: 96, fps: 20, seconds: 4.4 },
  { film: "sad", kind: "sprite", box: 96, fps: 20, seconds: 4.4, id: "sad", tone: "light" },
  { film: "still", kind: "sprite", box: 96, fps: 4, seconds: 1 },
  { film: "still", kind: "sprite", box: 96, fps: 4, seconds: 1, id: "still", tone: "light" },
  { film: "calm", kind: "eyes", box: 80, fps: 20, seconds: 4 },
  { film: "calm", kind: "eyes", box: 80, fps: 20, seconds: 4, id: "eyes", tone: "light" },
  { film: "explosion", kind: "video", box: 420, fps: 24 },
  { film: "droopy", kind: "video", box: 420, fps: 24 },
  { film: "tide", kind: "video", box: 420, fps: 24 },
  { film: "hero", kind: "video", box: 360, fps: 24 },
  { film: "attentive", kind: "video", box: 320, fps: 16 },
  { film: "curious", kind: "video", box: 320, fps: 16 },
  { film: "wink", kind: "video", box: 320, fps: 16 },
  { film: "sad", kind: "video", box: 320, fps: 20, id: "sad-hd" },
  { film: "welcome", kind: "video", box: 640, fps: 12 },
  { film: "welcome", kind: "video", box: 640, fps: 12, tone: "light" },
];

function framesFor(spec: Spec) {
  const film = FILMS.find((f) => f.id === spec.film)!;
  const seconds = spec.seconds ?? film.duration;
  const count = Math.round(seconds * spec.fps);
  const frames = [];
  for (let i = 0; i < count; i++) {
    const canvas = renderFilmPng(
      spec.film,
      (i / count) * seconds,
      spec.box,
      spec.tone === "light" ? LIGHT : undefined,
    );
    frames.push(canvas.toBuffer("image/png"));
  }
  return { count, seconds, frames };
}

async function bakeEyes(spec: Spec) {
  const view = eyeWindow(spec.film);
  const width = spec.box;
  const height = Math.round((spec.box * view.height) / view.width);
  const count = Math.round((spec.seconds ?? 1) * spec.fps);
  const frames = [];
  for (let i = 0; i < count; i++) {
    const canvas = createCanvas(width, height);
    const ctx = canvas.getContext("2d") as unknown as Ctx;
    const film = FILMS.find((f) => f.id === spec.film)!;
    const frame = evaluate(film, (i / count) * (spec.seconds ?? 1));
    renderEyes(ctx, film, frame, spec.tone === "light" ? LIGHT : "#1a1a1a", 1, view, path);
    frames.push(canvas.toBuffer("image/png"));
  }
  const png = await sharp({
    create: {
      width,
      height: height * count,
      channels: 4,
      background: { r: 0, g: 0, b: 0, alpha: 0 },
    },
  })
    .composite(frames.map((input, i) => ({ input, top: i * height, left: 0 })))
    .webp({ lossless: true, effort: 6 })
    .toBuffer();
  const key = `eyes${spec.tone === "light" ? "-light" : ""}`;
  writeFileSync(join(OUT, `${key}.webp`), png);
  return { frames: count, seconds: spec.seconds ?? 1, bytes: png.length, width, height, key };
}

async function bakeSprite(spec: Spec) {
  const { count, seconds, frames } = framesFor(spec);
  const strip = sharp({
    create: {
      width: spec.box,
      height: spec.box * count,
      channels: 4,
      background: { r: 0, g: 0, b: 0, alpha: 0 },
    },
  });
  const png = await strip
    .composite(frames.map((input, i) => ({ input, top: i * spec.box, left: 0 })))
    .webp({ lossless: true, effort: 6 })
    .toBuffer();
  const key = `${spec.id ?? spec.film}${spec.tone === "light" ? "-light" : ""}`;
  writeFileSync(join(OUT, `${key}.webp`), png);
  return { frames: count, seconds, bytes: png.length, key };
}

function bakeVideo(spec: Spec) {
  const { count, seconds } = framesFor(spec);
  const dir = join(TMP, spec.film);
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  // Re-render to disk (framesFor keeps buffers in memory; write them out here).
  for (let i = 0; i < count; i++) {
    const canvas = renderFilmPng(
      spec.film,
      (i / count) * seconds,
      spec.box,
      spec.tone === "light" ? LIGHT : undefined,
    );
    writeFileSync(join(dir, `${String(i).padStart(4, "0")}.png`), canvas.toBuffer("image/png"));
  }
  const outKey = `${spec.id ?? spec.film}${spec.tone === "light" ? "-light" : ""}`;
  const out = join(OUT, `${outKey}.webm`);
  execFileSync("ffmpeg", [
    "-y",
    "-loglevel",
    "error",
    "-framerate",
    String(spec.fps),
    "-i",
    join(dir, "%04d.png"),
    "-c:v",
    "libvpx-vp9",
    "-pix_fmt",
    "yuva420p",
    "-b:v",
    "0",
    "-crf",
    "28",
    "-row-mt",
    "1",
    "-cpu-used",
    "5",
    "-deadline",
    "realtime",
    "-auto-alt-ref",
    "0",
    "-loop",
    "0",
    out,
  ]);
  const bytes = statSync(out).size as number;
  return { frames: count, seconds, bytes, key: outKey };
}

async function main() {
  const pngOnly = process.argv.includes("--png-only");
  mkdirSync(OUT, { recursive: true });
  const entries: Record<string, unknown> = {};
  for (const spec of SPECS) {
    if (pngOnly && spec.kind === "video") continue;
    const started = performance.now();
    const result =
      spec.kind === "sprite"
        ? await bakeSprite(spec)
        : spec.kind === "eyes"
          ? await bakeEyes(spec)
          : bakeVideo(spec);
    const ms = Math.round(performance.now() - started);
    const key = (result as { key: string }).key;
    entries[key] = {
      kind: spec.kind === "eyes" ? "sprite" : spec.kind,
      box: spec.box,
      fps: spec.fps,
      frames: result.frames,
      seconds: result.seconds,
      bytes: result.bytes,
      file: `${key}.${spec.kind === "video" ? "webm" : "webp"}`,
      ...(spec.kind === "eyes"
        ? {
            width: (result as unknown as { width: number }).width,
            height: (result as unknown as { height: number }).height,
          }
        : {}),
    };
    console.log(
      `${spec.film.padEnd(10)} ${spec.kind} ${String(result.frames).padStart(4)}f ${(result.bytes / 1024).toFixed(1)}KB ${ms}ms`,
    );
  }
  if (!pngOnly) {
    const manifest = `// Generated by tools/mascot-bake/bake.ts. Do not edit.\nexport const ATLAS = ${JSON.stringify(entries, null, 2)} as const;\n`;
    writeFileSync(join(OUT, "manifest.ts"), manifest);
    console.log(`manifest -> ${OUT}/manifest.ts`);
  }
}

if (import.meta.main) await main();
