/**
 * Every static copy of the mascot, from the mesh renderer's one geometry pass:
 * the README's stills, the installer's loop and the site's SVG paths. Written
 * by `bun tools/mascot/mesh-artifacts.ts`, guarded by the drift test beside it.
 */
import { writeFileSync } from "node:fs";
import { mkdirSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { ANIMS, FACES, type ExpressionId } from "../../apps/renderer/src/mascot/mesh/data.ts";
import { buildFrame, HALF, type Frame } from "../../apps/renderer/src/mascot/mesh/geometry.ts";
import {
  concreteFace,
  readBody,
  type Anim,
  type Face,
} from "../../apps/renderer/src/mascot/mesh/rig.ts";
import { capsulePath, outlinePath } from "../../apps/renderer/src/mascot/mesh/render.ts";
import { meshReadmeSvg } from "./readme-mesh.ts";

const root = resolve(import.meta.dir, "../..");

// The static copies are read on light and dark pages alike, so they use fixed tones.
const INK = "#1a1a1a";
const PAPER = "#faf9f6";
const BLOT = "#e5ddd2";
const RIM = "#4e4b47";
const NOTIFICATION = "#3b93f0";

const r2 = (n: number) => String(Math.round(n * 100) / 100);

function stillFrame(anim: Anim, faceId: ExpressionId | null, t = 0): Frame {
  const face: Face = concreteFace(faceId ? FACES[faceId]! : anim.face!);
  const body = readBody(anim.body, t);
  return buildFrame(anim, body, face, faceId ?? "none", face.gaze, 1, { x: 0, y: 0 }, t);
}

function eyeMarkup(frame: Frame) {
  return Array.from({ length: frame.holeCount }, (_, index) => {
    const eye = frame.holes[index]!;
    return {
      d: capsulePath(eye.w, eye.h),
      transform: `matrix(${r2(eye.ax)},${r2(eye.ay * eye.k)},${r2(eye.cx)},${r2(eye.cy * eye.k)},${r2(eye.x)},${r2(eye.y)})`,
    };
  });
}

/**
 * The README stills: the blot in bone with its rim, ink showing through the eye
 * holes. `notify` also cuts the dot's notch and paints the dot.
 */
function moodSvg(frame: Frame): string {
  const body = outlinePath(frame.parts[0]!, frame.partLengths[0]!);
  const eyes = eyeMarkup(frame)
    .map((eye) => `<path d="${eye.d}" transform="${eye.transform}" fill="#000"/>`)
    .join("");
  const notch = frame.notch
    ? `<circle cx="${r2(frame.notch.x)}" cy="${r2(frame.notch.y)}" r="${r2(frame.notch.r)}" fill="#000"/>`
    : "";
  const dot = frame.notif
    ? `<circle cx="${r2(frame.notif.x)}" cy="${r2(frame.notif.y)}" r="${r2(frame.notif.r)}" fill="${NOTIFICATION}"/>`
    : "";
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${-HALF} ${-HALF} ${HALF * 2} ${HALF * 2}" width="320" height="320">` +
    `<defs><mask id="m" maskUnits="userSpaceOnUse" x="${-HALF}" y="${-HALF}" width="${HALF * 2}" height="${HALF * 2}">` +
    `<path d="${body}" fill="#fff"/>${eyes}${notch}</mask></defs>` +
    `<g><path d="${body}" fill="none" stroke="${RIM}" stroke-opacity="0.25" stroke-width="3"/>` +
    `<g mask="url(#m)"><rect x="${-HALF}" y="${-HALF}" width="${HALF * 2}" height="${HALF * 2}" fill="${BLOT}"/></g></g>` +
    dot +
    `</svg>`
  );
}

/** The plain still: dark ink blot on paper, eyes and the dot's notch cut out. */
function plainStillSvg(frame: Frame): string {
  const body = outlinePath(frame.parts[0]!, frame.partLengths[0]!);
  const eyes = eyeMarkup(frame)
    .map((eye) => `<path d="${eye.d}" transform="${eye.transform}" fill="#000"/>`)
    .join("");
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${-HALF} ${-HALF} ${HALF * 2} ${HALF * 2}" width="320" height="320">` +
    `<defs><path id="inkling-body" d="${body}"/>` +
    `<mask id="inkling" maskUnits="userSpaceOnUse" x="${-HALF}" y="${-HALF}" width="${HALF * 2}" height="${HALF * 2}">` +
    `<use href="#inkling-body" fill="#fff"/>${eyes}</mask></defs>` +
    `<use href="#inkling-body" fill="${PAPER}"/>` +
    `<g mask="url(#inkling)"><rect x="${-HALF}" y="${-HALF}" width="${HALF * 2}" height="${HALF * 2}" fill="${INK}"/></g>` +
    `</svg>`
  );
}

/** The site's still blot: one frame and a box tight around it, so a tile fills like the old one. */
function sitePaths(frame: Frame) {
  const margin = 6;
  const side = Math.max(frame.right - frame.left, frame.bottom - frame.top) + margin * 2;
  const box = [
    (frame.left + frame.right) / 2 - side / 2,
    (frame.top + frame.bottom) / 2 - side / 2,
    side,
    side,
  ].map(r2);
  return `${JSON.stringify(
    {
      generated: "tools/mascot/mesh-artifacts.ts from the mesh geometry",
      viewBox: box.join(" "),
      body: outlinePath(frame.parts[0]!, frame.partLengths[0]!),
      eyes: eyeMarkup(frame),
    },
    null,
    2,
  )}\n`;
}

/** `[path, contents]` for every file a consumer reads. */
export function artifacts(): [string, string][] {
  const drift = ANIMS.drift!;
  const rest = stillFrame(drift, null);
  return [
    ["docs/assets/mascots/inkling-splash-idle.svg", `${moodSvg(rest)}\n`],
    ["docs/assets/mascots/inkling-splash-wink.svg", `${moodSvg(stillFrame(ANIMS.wink!, null))}\n`],
    ["docs/assets/mascots/inkling-splash-wide.svg", `${moodSvg(stillFrame(drift, "surpris"))}\n`],
    [
      "docs/assets/mascots/inkling-splash-notify.svg",
      `${moodSvg(stillFrame(ANIMS.notify!, null))}\n`,
    ],
    ["docs/assets/mascots/inkling-splash-still.svg", `${plainStillSvg(rest)}\n`],
    ["docs/assets/mascots/inkling-splash-loop.svg", `${meshReadmeSvg(true)}\n`],
    ["apps/site/src/landing/blot-paths.json", sitePaths(rest)],
  ];
}

if (import.meta.main) {
  for (const [path, text] of artifacts()) {
    const file = resolve(root, path);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, text);
  }
  console.log(`wrote ${artifacts().length} mascot artifacts`);
}
