/**
 * README mascot from the prototype's data path: a 24 s SMIL loop and a still,
 * with the same path-and-mask contract as `readme-loop.ts`.
 * Run with `--write` to regenerate the prototype SVGs.
 */
import { writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { ANIMS, FACES, type ExpressionId } from "../../apps/renderer/src/mascot/mesh/data.ts";
import { buildFrame, HALF, RING } from "../../apps/renderer/src/mascot/mesh/geometry.ts";
import {
  concreteFace,
  lerpFace,
  readBody,
  type Face,
} from "../../apps/renderer/src/mascot/mesh/rig.ts";
import { outlinePath } from "../../apps/renderer/src/mascot/mesh/render.ts";
import { blinkScale, liveliness, REST_GAZE } from "../../apps/renderer/src/mascot/bot/face.ts";

export const LOOP_SECONDS = 24;
const INK = "#1a1a1a";
const PAPER = "#faf9f6";

const PLACEMENT = { yaw: 15, pitch: 24, roll: REST_GAZE.roll, split: 10.5 };
const PERFORMANCE: ReadonlyArray<readonly [number, string]> = [
  [0, "neutre"],
  [5.6, "curieux"],
  [9.0, "heureux"],
  [13.2, "neutre"],
  [16.0, "somnolent"],
  [19.4, "attentif"],
  [22.2, "neutre"],
];
const MORPH = 0.45;

function faceAt(t: number): Face {
  let index = 0;
  while (index + 1 < PERFORMANCE.length && t >= PERFORMANCE[index + 1]![0]) index++;
  const to = concreteFace(FACES[PERFORMANCE[index]![1] as ExpressionId]!);
  if (index === 0) return to;
  const from = concreteFace(FACES[PERFORMANCE[index - 1]![1] as ExpressionId]!);
  const k = Math.min(1, Math.max(0, (t - PERFORMANCE[index]![0]) / MORPH));
  return lerpFace(from, to, 1 - (1 - k) ** 5);
}

function frameAt(t: number) {
  const anim = ANIMS.welcome!;
  const face = faceAt(t);
  const life = liveliness(t, {});
  const body = readBody(anim.body, t);
  const gaze = {
    yaw: PLACEMENT.yaw + (face.gaze.yaw - FACES.neutre!.gaze.yaw) + life.dYaw,
    pitch: PLACEMENT.pitch + (face.gaze.pitch - FACES.neutre!.gaze.pitch) + life.dPitch,
    roll: face.gaze.roll + life.dRoll,
  };
  return buildFrame(
    anim,
    { ...body, sy: body.sy * life.breath },
    { ...face, split: PLACEMENT.split },
    "neutre",
    gaze,
    life.lid,
    { x: life.driftX, y: life.driftY },
    t,
  );
}

const r2 = (n: number) => String(Math.round(n * 100) / 100);
const frac = (t: number) => String(Math.round((t / LOOP_SECONDS) * 1e6) / 1e6);

const BODY_TIMES = Array.from({ length: LOOP_SECONDS + 1 }, (_, i) => i);

function lid(t: number) {
  return blinkScale(liveliness(t, { wander: 0 }).lid);
}

function blinkInstants(): number[] {
  const out: number[] = [];
  const step = 0.001;
  for (let t = 0; t < LOOP_SECONDS; t += step) {
    if (lid(t) === 1) continue;
    let end = t;
    while (end < LOOP_SECONDS && lid(end) < 1) end += step;
    out.push(t, end);
    t = end;
  }
  return out;
}

const EYE_TIMES = [
  ...new Set([
    ...BODY_TIMES,
    ...PERFORMANCE.flatMap(([at]) => [at, at + 0.15, at + 0.3, at + MORPH]),
    ...blinkInstants(),
  ]),
].sort((a, b) => a - b);

function animateD(times: number[], value: (t: number) => string) {
  const values = times.map((t, i) => value(i === times.length - 1 ? 0 : t));
  return `<animate attributeName="d" dur="${LOOP_SECONDS}s" repeatCount="indefinite" keyTimes="${times.map(frac).join(";")}" values="${values.join(";")}"/>`;
}

function eyeTransform(eye: number, t: number) {
  const frame = frameAt(t);
  const placed = frame.holes[eye];
  if (!placed) return "matrix(1,0,0,1,0,0)";
  return `matrix(${r2(placed.ax)},${r2(placed.ay * placed.k)},${r2(placed.cx)},${r2(placed.cy * placed.k)},${r2(placed.x)},${r2(placed.y)})`;
}

function capsule(w: number, h: number) {
  const hw = w / 2;
  const hh = h / 2;
  const r = Math.min(hw, hh);
  return `M${-hw} ${-hh + r}A${r} ${r} 0 0 1 ${-hw + r} ${-hh}L${hw - r} ${-hh}A${r} ${r} 0 0 1 ${hw} ${-hh + r}L${hw} ${hh - r}A${r} ${r} 0 0 1 ${hw - r} ${hh}L${-hw + r} ${hh}A${r} ${r} 0 0 1 ${-hw} ${hh}Z`;
}

export function meshReadmeSvg(animated: boolean): string {
  const first = frameAt(0);
  const vb = HALF;
  const bodyD = outlinePath(first.parts[0]!, first.partLengths[0] ?? RING);
  const eyes = first.holes
    .map(
      (eye, index) =>
        `<g${animated ? ` class="inkling-eye-${index}"` : ""} transform="${eyeTransform(index, 0)}">` +
        `<path d="${capsule(eye.w, eye.h)}" fill="#000"/></g>`,
    )
    .join("");
  const style = animated
    ? `<style>${[0, 1]
        .map(
          (eye) =>
            `.inkling-eye-${eye}{animation:inkling-look-${eye} ${LOOP_SECONDS}s linear infinite}` +
            `@keyframes inkling-look-${eye}{${EYE_TIMES.map(
              (t) => `${r2((100 * t) / LOOP_SECONDS)}%{transform:${eyeTransform(eye, t + 0.0001)}}`,
            ).join("")}}`,
        )
        .join("")}</style>`
    : "";
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${-vb} ${-vb} ${vb * 2} ${vb * 2}" width="320" height="320">` +
    style +
    `<defs><path id="mesh-body" d="${bodyD}">${animated ? animateD(BODY_TIMES, (t) => outlinePath(frameAt(t).parts[0]!, RING)) : ""}</path>` +
    `<mask id="mesh" maskUnits="userSpaceOnUse" x="${-vb}" y="${-vb}" width="${vb * 2}" height="${vb * 2}">` +
    `<use href="#mesh-body" fill="#fff"/>${eyes}</mask></defs>` +
    `<use href="#mesh-body" fill="${PAPER}"/>` +
    `<g mask="url(#mesh)"><rect x="${-vb}" y="${-vb}" width="${vb * 2}" height="${vb * 2}" fill="${INK}"/></g>` +
    `</svg>`
  );
}

if (import.meta.main) {
  const svg = meshReadmeSvg(false);
  console.log(`still ${svg.length} bytes`);
  if (process.argv.includes("--write")) {
    const dir = resolve(import.meta.dir, "../../docs/assets/mascots");
    writeFileSync(resolve(dir, "inkling-mesh-still.svg"), `${meshReadmeSvg(false)}\n`);
    writeFileSync(resolve(dir, "inkling-mesh-loop.svg"), `${meshReadmeSvg(true)}\n`);
    console.log("wrote docs/assets/mascots/inkling-mesh-{still,loop}.svg");
  }
}
