// The ink extremes as stills: a contact sheet of each state over its own clock,
// at the two sizes the product uses. Run `bun tools/mascot/extremes.ts`.
import { writeFileSync } from "node:fs";
import { FigureEngine, type Frame } from "../../apps/renderer/src/mascot/figure/engine";
import { VIEW_HALF } from "../../apps/renderer/src/mascot/figure/model";
import { bodyPath, eyeMatrix, eyePath } from "./svg.ts";

const STATES = { "inkling-explosion": 2.4, "inkling-droop": 7 } as const;
const TIMES = [0.1, 0.25, 0.4, 0.55, 0.7, 0.9] as const;
// Fixed, not app tokens: a sheet is read outside the app.
const INK = "#14110f";
const PAPER = "#fbf6ec";

const r2 = (v: number) => Math.round(v * 100) / 100;

/** A traced loop as a closed path through its edges' midpoints, as the canvas paints it. */
function loopPath(loop: Float32Array) {
  const n = loop.length / 2;
  let d = `M${r2((loop[0]! + loop[2 * (n - 1)]!) / 2)} ${r2((loop[1]! + loop[2 * (n - 1) + 1]!) / 2)}`;
  for (let i = 0; i < n; i++) {
    const x = loop[2 * i]!;
    const y = loop[2 * i + 1]!;
    const nx = loop[2 * ((i + 1) % n)]!;
    const ny = loop[2 * ((i + 1) % n) + 1]!;
    d += `Q${r2(x)} ${r2(y)} ${r2((x + nx) / 2)} ${r2((y + ny) / 2)}`;
  }
  return `${d}Z`;
}

/** One figure: the ink loops, or the body outline, with the eyes cut out of it. */
function figure(frame: Frame, size: number) {
  const body = frame.ink?.length ? frame.ink.map(loopPath).join("") : bodyPath(frame);
  const eyes = frame.eyes
    .map((eye) => `<path transform="${eyeMatrix(eye)}" d="${eyePath(eye)}"/>`)
    .join("");
  // The eyes are holes in the body, so each cell's paper is what shows through them.
  return (
    `<svg width="${size}" height="${size}" viewBox="${-VIEW_HALF} ${-VIEW_HALF} ${VIEW_HALF * 2} ${VIEW_HALF * 2}">` +
    `<path d="${body}" fill="${INK}" fill-rule="evenodd"/>` +
    `<g fill="${PAPER}">${eyes}</g>` +
    `</svg>`
  );
}

const rows: string[] = [];
for (const [state, duration] of Object.entries(STATES)) {
  const frames = TIMES.map((f) => {
    const engine = new FigureEngine(state as keyof typeof STATES, null);
    return engine.sample(f * duration);
  });
  const cells = frames
    .map((frame, i) => {
      const loops = frame.ink?.length ?? 0;
      if (!loops) throw new Error(`${state} at ${TIMES[i]}s traced no ink`);
      return `<figure>${figure(frame, 320)}<figcaption>t=${TIMES[i]}s · ${loops} loop${loops > 1 ? "s" : ""}</figcaption></figure>`;
    })
    .join("");
  const small = frames.map((frame) => `<span>${figure(frame, 40)}</span>`).join("");
  rows.push(
    `<h2>${state.replace("inkling-", "")}</h2><div class="row">${cells}</div><div class="row small">${small}</div>`,
  );
}

const html = `<!doctype html><meta charset="utf-8"><title>Ink extremes</title>
<style>
  body { margin: 0; padding: 24px; background: #101010; color: #e7e2d8; font: 13px/1.4 system-ui, sans-serif; }
  h2 { margin: 24px 0 8px; font-size: 14px; font-weight: 600; letter-spacing: 0.08em; text-transform: uppercase; }
  .row { display: flex; gap: 12px; align-items: flex-end; }
  .row.small { gap: 24px; margin: 12px 0 8px; }
  figure { margin: 0; background: ${PAPER}; border-radius: 6px; padding: 6px; }
  figcaption { color: #6b6459; font-size: 11px; padding-top: 4px; }
  span { background: ${PAPER}; border-radius: 3px; padding: 2px; display: inline-block; }
</style>
${rows.join("\n")}
`;
writeFileSync(new URL("./extremes.html", import.meta.url), html);
console.log("wrote tools/mascot/extremes.html · 320 px and 40 px");
