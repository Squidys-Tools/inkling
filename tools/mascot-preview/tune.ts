// Prints the field body's radius profile next to the old engine's, and writes
// render strips. `bun tools/mascot-preview/tune.ts [outDir]`
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { INKLING_STATES } from "../../apps/renderer/src/mascot/bot/inklingStates.ts";
import { FACES, STATE_BY_ID } from "../../apps/renderer/src/mascot/field/animations.ts";
import { evaluate, surfaceRadius } from "../../apps/renderer/src/mascot/field/evaluate.ts";
import { encodePng } from "./png.ts";
import { contactSheet, rasterize } from "./raster.ts";

const out = process.argv[2] ?? "/tmp/mascot-tune";
mkdirSync(out, { recursive: true });

const body = (id: string, face: string, t: number) => {
  const state = STATE_BY_ID.get(id)!;
  return evaluate(state, { t, face: FACES[face]! });
};

console.log("angle  old-drift  field-drift  field-idle  field-notify");
const drift = INKLING_STATES.find((s) => s.id === "inkling-drift")!;
for (let i = 0; i < 16; i++) {
  const a = (i / 16) * Math.PI * 2;
  // Old engine: radii are a polar function of the angle, rotating with `rot`.
  const pose = drift.pose(0);
  const idx = Math.round(((a - pose.sil.rot + Math.PI * 4) / (Math.PI * 2)) * 64) % 64;
  const old = pose.sil.radii[idx]!;
  const d = body("inkling-drift", "drift", 0);
  const idle = body("idle", "neutre", 0);
  const notify = body("notify", "notify", 0);
  const f = (frame: typeof d) => surfaceRadius(frame, a).toFixed(3).padStart(6);
  console.log(
    `${((a * 180) / Math.PI).toFixed(0).padStart(4)}  ${old.toFixed(3).padStart(9)}  ${f(d)}  ${f(idle)}  ${f(notify)}`,
  );
}

const strip = (id: string, face: string, times: number[], size: number) => {
  const tiles = times.map((t) => {
    const frame = body(id, face, t);
    const rgba = rasterize(frame, size, size, "#1a1a1a", [0.97, 0.97, 0.95]);
    return { rgba, width: size, height: size };
  });
  return contactSheet(tiles, times.length, size > 100 ? 24 : 8, [0.9, 0.9, 0.88]);
};

const samples = [0, 0.9, 1.8, 2.7];
const sheet = strip("inkling-drift", "drift", samples, 160);
writeFileSync(join(out, "drift.png"), encodePng(sheet.width, sheet.height, sheet.rgba));
const small = strip("inkling-drift", "drift", samples, 40);
writeFileSync(join(out, "drift40.png"), encodePng(small.width, small.height, small.rgba));
const hero = strip("inkling-drift", "drift", [0], 344);
writeFileSync(join(out, "hero.png"), encodePng(hero.width, hero.height, hero.rgba));
console.log("wrote", out);
