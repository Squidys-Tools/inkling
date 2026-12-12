/**
 * Every static copy of the mascot, from the prototype's one geometry pass:
 * the README still and loop, the site's inline-SVG paths, and the installer's
 * standalone file. Run `bun tools/mascot/mesh-artifacts.ts`.
 */
import { writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { ANIMS } from "../../apps/renderer/src/mascot/mesh/data.ts";
import { buildFrame } from "../../apps/renderer/src/mascot/mesh/geometry.ts";
import { concreteFace, readBody } from "../../apps/renderer/src/mascot/mesh/rig.ts";
import { outlinePath } from "../../apps/renderer/src/mascot/mesh/render.ts";
import { meshReadmeSvg } from "./readme-mesh.ts";

const root = resolve(import.meta.dir, "../..");

function still() {
  const anim = ANIMS.drift!;
  const face = concreteFace(anim.face!);
  const body = readBody(anim.body, 0);
  return buildFrame(anim, body, face, "none", face.gaze, 1, { x: 0, y: 0 }, 0);
}

const frame = still();
const body = outlinePath(frame.parts[0]!, frame.partLengths[0]!);
const eye = (index: number) => {
  const placed = frame.holes[index]!;
  const hw = placed.w / 2;
  const hh = placed.h / 2;
  const r = Math.min(hw, hh);
  return {
    d: `M${-hw} ${-hh + r}A${r} ${r} 0 0 1 ${-hw + r} ${-hh}L${hw - r} ${-hh}A${r} ${r} 0 0 1 ${hw} ${-hh + r}L${hw} ${hh - r}A${r} ${r} 0 0 1 ${hw - r} ${hh}L${-hw + r} ${hh}A${r} ${r} 0 0 1 ${-hw} ${hh - r}Z`,
    matrix: `matrix(${placed.ax},${placed.ay * placed.k},${placed.cx},${placed.cy * placed.k},${placed.x},${placed.y})`,
  };
};

const paths = `{
  "_generated": "tools/mascot/mesh-artifacts.ts from the mesh geometry",
"body": ${JSON.stringify(body)},
  "eyes": ${JSON.stringify([eye(0), eye(1)])}
}
`;

const installer = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="-158 -158 316 316" width="120" height="120" role="presentation">
  <defs>
    <path id="inkling-body" d="${body}"/>
    <mask id="inkling-mask" maskUnits="userSpaceOnUse" x="-158" y="-158" width="316" height="316">
      <use href="#inkling-body" fill="#fff"/>
      <g transform="${eye(0).matrix}"><path d="${eye(0).d}" fill="#000"/></g>
      <g transform="${eye(1).matrix}"><path d="${eye(1).d}" fill="#000"/></g>
    </mask>
  </defs>
  <use href="#inkling-body" fill="#e5ddd2"/>
  <g mask="url(#inkling-mask)"><rect x="-158" y="-158" width="316" height="316" fill="#141210"/></g>
</svg>
`;

const dir = resolve(root, "docs/assets/mascots");
writeFileSync(resolve(dir, "inkling-mesh-still.svg"), `${meshReadmeSvg(false)}\n`);
writeFileSync(resolve(dir, "inkling-mesh-loop.svg"), `${meshReadmeSvg(true)}\n`);
writeFileSync(resolve(root, "docs/assets/mascots/inkling-mesh-paths.json"), paths);
writeFileSync(resolve(root, "apps/setup/ui/inkling-mesh.svg"), installer);
console.log("wrote README still/loop, site paths, installer svg");
