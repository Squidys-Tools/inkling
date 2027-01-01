import { createHash } from "node:crypto";
import { existsSync } from "node:fs";
import { mkdir, readdir, readFile, rename } from "node:fs/promises";
import { basename, join } from "node:path";
import { fileURLToPath } from "node:url";
import sharp, { type Sharp } from "sharp";
import { normalizePath, type Plugin } from "vite";

const id = "virtual:site-media";
const source = fileURLToPath(new URL("./src/media/", import.meta.url));
const sharedScreenshots = fileURLToPath(new URL("../../assets/screenshots/", import.meta.url));
const cache = fileURLToPath(
  new URL("../../node_modules/.cache/inkling-site-media/", import.meta.url),
);

// The narrower copies each folder gets. A width at or above the original's is skipped, and the
// original is always the widest choice, byte for byte, so no screen gets a softer picture.
const folders: Record<string, { dir: string; widths: number[] }> = {
  art: { dir: join(source, "art"), widths: [480, 960, 1440, 1920] },
  app: { dir: sharedScreenshots, widths: [640, 1088, 1600] },
  things: { dir: join(source, "things"), widths: [120, 240, 480] },
  nav: { dir: join(source, "nav"), widths: [] },
};

// The hero's meadow fills a screen taller than it is wide by its height, so a phone draws only its
// middle. This crop is that middle at full resolution: within (max-aspect-ratio: 8/9) the hero
// draws it exactly as it draws the whole painting.
const crops: Record<string, { from: string; left: number; width: number; widths: number[] }> = {
  "art/meadow-portrait": { from: "art/meadow", left: 720, width: 1440, widths: [720, 1080, 1440] },
  // The download page's art fills a box at least 100svh tall. Within (max-aspect-ratio: 3/4) that
  // box is narrower than it is tall even where the browser's bars take a quarter of the screen,
  // so a square from the middle of each painting is all a phone sees.
  "art/hills-portrait": { from: "art/hills", left: 421, width: 957, widths: [957] },
  "art/oaks-portrait": { from: "art/oaks", left: 374, width: 1052, widths: [1052] },
  "art/ridges-portrait": { from: "art/ridges", left: 529, width: 742, widths: [742] },
  "art/sky-portrait": { from: "art/sky", left: 524, width: 752, widths: [752] },
};

const QUALITY = 82;
// A crop is re-encoded at full size, so it keeps more of the original's detail than a smaller copy needs.
const CROP_QUALITY = 88;

type Source = { width: number; file: string };
type Entry = { width: number; height: number; sources: Source[] };

async function write(file: string, image: Sharp, quality: number) {
  if (existsSync(file)) return;
  await mkdir(join(file, ".."), { recursive: true });
  const partial = `${file}.${process.pid}.tmp`;
  await image.webp({ quality, effort: 6 }).toFile(partial);
  await rename(partial, file);
}

async function build() {
  const entries: Record<string, Entry> = {};
  const work: Promise<void>[] = [];
  for (const [folder, spec] of Object.entries(folders)) {
    for (const name of (await readdir(spec.dir)).sort()) {
      if (!name.endsWith(".webp")) continue;
      const file = join(spec.dir, name);
      const bytes = await readFile(file);
      const { width = 0, height = 0 } = await sharp(bytes).metadata();
      const key = `${folder}/${basename(name, ".webp")}`;
      const stamp = createHash("sha256")
        .update(bytes)
        .update(String(QUALITY))
        .digest("hex")
        .slice(0, 12);
      const sources: Source[] = [];
      for (const w of spec.widths.filter((w) => w < width)) {
        const out = join(cache, stamp, `${basename(name, ".webp")}-${w}.webp`);
        work.push(write(out, sharp(bytes).resize({ width: w }), QUALITY));
        sources.push({ width: w, file: out });
      }
      sources.push({ width, file });
      entries[key] = { width, height, sources };
    }
  }
  for (const [key, crop] of Object.entries(crops)) {
    const from = entries[crop.from];
    if (!from) throw new Error(`site media: ${key} crops ${crop.from}, which is not in src/media`);
    const bytes = await readFile(from.sources.at(-1)!.file);
    const stamp = createHash("sha256")
      .update(bytes)
      .update(JSON.stringify([crop, QUALITY, CROP_QUALITY]))
      .digest("hex")
      .slice(0, 12);
    const region = { left: crop.left, top: 0, width: crop.width, height: from.height };
    const sources = crop.widths.map((w) => {
      const out = join(cache, stamp, `${basename(key)}-${w}.webp`);
      const image = sharp(bytes).extract(region);
      work.push(
        write(
          out,
          w < crop.width ? image.resize({ width: w }) : image,
          w < crop.width ? QUALITY : CROP_QUALITY,
        ),
      );
      return { width: w, file: out };
    });
    entries[key] = { width: crop.width, height: from.height, sources };
  }
  await Promise.all(work);
  return entries;
}

/**
 * `virtual:site-media`: every picture under `src/media/<folder>/` with the narrower copies a
 * `srcset` offers. Copies are made with sharp once per source and kept in node_modules/.cache;
 * Vite then fingerprints every file into /assets/, where apps/site/worker.ts caches it for a year.
 */
export function siteMedia(): Plugin {
  let entries: Promise<Record<string, Entry>> | undefined;
  return {
    name: "inkling-site-media",
    resolveId: (request) => (request === id ? `\0${id}` : null),
    async load(request) {
      if (request !== `\0${id}`) return null;
      entries ??= build();
      const imports: string[] = [];
      const body = Object.entries(await entries).map(([key, entry]) => {
        const sources = entry.sources.map((s) => {
          const name = `u${imports.length}`;
          imports.push(
            `import ${name} from ${JSON.stringify(`${normalizePath(s.file)}?url&no-inline`)};`,
          );
          return `{ width: ${s.width}, src: ${name} }`;
        });
        return `${JSON.stringify(key)}: { width: ${entry.width}, height: ${entry.height}, sources: [${sources.join(", ")}] }`;
      });
      return `${imports.join("\n")}\nexport default {\n${body.join(",\n")}\n};\n`;
    },
  };
}
