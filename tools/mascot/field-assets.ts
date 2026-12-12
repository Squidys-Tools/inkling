// `bun tools/mascot/field-assets.ts` writes the static SVG from the same body
// function the shader runs: the artifact is the mascot, not a redrawing of it.
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { FACES, STATE_BY_ID } from "../../apps/renderer/src/mascot/field/animations.ts";
import {
  evaluate,
  HALF,
  type Eye,
  type FieldFrame,
} from "../../apps/renderer/src/mascot/field/evaluate.ts";
import { contours, simplify, type Polyline } from "../mascot-preview/contour.ts";

const SIZE = 100; // viewBox units per body radius
const INK = "#1a1a1a";

function capsuleLoop(eye: Eye, steps = 24): Polyline {
  const r = Math.min(eye.hw, eye.hh);
  const hx = eye.hw - r;
  const hy = eye.hh - r;
  const points: Polyline = [];
  const corner = (cx: number, cy: number, from: number) => {
    for (let i = 0; i <= steps; i++) {
      const a = from + (i / steps) * (Math.PI / 2);
      points.push([cx + Math.cos(a) * r, cy + Math.sin(a) * r]);
    }
  };
  corner(hx, -hy, -Math.PI / 2);
  corner(hx, hy, 0);
  corner(-hx, hy, Math.PI / 2);
  corner(-hx, -hy, Math.PI);
  return points.map(([x, y]) => [
    eye.cx + eye.ax * x + eye.bx * y,
    eye.cy + eye.k * (eye.ay * x + eye.by * y),
  ]);
}

function openLoop(loop: Polyline): Polyline {
  // A closed loop repeats its first point, which the simplifier reads as a
  // zero-length segment and collapses. Drop the repeat, then start the ring at
  // the point farthest from the first, so both ends are far apart.
  const ring = loop.length > 1 ? loop.slice(0, -1) : loop;
  let far = 0;
  let best = -1;
  for (let i = 1; i < ring.length; i++) {
    const d = Math.hypot(ring[i]![0] - ring[0]![0], ring[i]![1] - ring[0]![1]);
    if (d > best) {
      best = d;
      far = i;
    }
  }
  return [...ring.slice(far), ...ring.slice(0, far)];
}

function pathOf(loops: Polyline[]): string {
  return loops
    .map((loop) => {
      const simplified = simplify(openLoop(loop), 0.004);
      return `${simplified
        .map(
          ([x, y], i) => `${i === 0 ? "M" : "L"}${(x * SIZE).toFixed(1)} ${(y * SIZE).toFixed(1)}`,
        )
        .join("")}Z`;
    })
    .join("");
}

export function stillSvg(frame: FieldFrame): string {
  const body = pathOf(contours(frame));
  const eyes = frame.eyes.map((eye) => pathOf([capsuleLoop(eye)])).join("");
  const view = -HALF * SIZE;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${view} ${view} ${HALF * 2 * SIZE} ${HALF * 2 * SIZE}"><path fill="${INK}" fill-rule="evenodd" d="${body}${eyes}"/></svg>\n`;
}

const frame = evaluate(STATE_BY_ID.get("inkling-drift")!, { t: 0, face: FACES.drift! });
const svg = stillSvg(frame);
const target = join(import.meta.dir, "../../docs/assets/mascots/inkling-splash-field.svg");
writeFileSync(target, svg);
console.log(`wrote ${target} (${svg.length} bytes)`);
