/**
 * Deterministic frame sheets for the renders: every product state and both
 * extremes at one size, and the mesh beside the shipped engine state by state.
 * `?kind=mesh|compare&size=320|40`, captured by `capture.cjs`.
 */
import { BotEngine } from "../../../apps/renderer/src/mascot/bot/engine";
import { EXPRESSION_BY_ID } from "../../../apps/renderer/src/mascot/bot/expressions";
import { liveliness, REST_GAZE } from "../../../apps/renderer/src/mascot/bot/face";
import { DEMI_VIEWBOX, RAYON } from "../../../apps/renderer/src/mascot/bot/repere";
import { SHAPE_BY_ID } from "../../../apps/renderer/src/mascot/bot/skins";
import type { StateId } from "../../../apps/renderer/src/mascot/bot/states";
import { drawFigure } from "../../../apps/renderer/src/mascot/draw.ts";
import { ANIMS, FACES, type ExpressionId } from "../../../apps/renderer/src/mascot/mesh/data.ts";
import { buildFrame } from "../../../apps/renderer/src/mascot/mesh/geometry.ts";
import { drawMesh } from "../../../apps/renderer/src/mascot/mesh/render.ts";
import { concreteFace, readBody } from "../../../apps/renderer/src/mascot/mesh/rig.ts";

const INK = "#141210";
const NOTIFICATION = "#3b93f0";
const ink = { ink: INK, paper: null, notification: NOTIFICATION };

const query = new URLSearchParams(location.search);
const kind = query.get("kind") ?? "mesh";
const size = Number(query.get("size") ?? 320);

function meshFrame(animId: string, faceId: ExpressionId, t: number) {
  const anim = ANIMS[animId]!;
  const face = concreteFace(anim.baseFace ? FACES[faceId]! : (anim.face ?? FACES.neutre!));
  const body = readBody(anim.body, t);
  return buildFrame(
    anim,
    body,
    face,
    anim.baseFace ? faceId : "none",
    face.gaze,
    liveliness(t, {}).lid,
    { x: 0, y: 0 },
    t,
  );
}

function canvas(width: number, height: number) {
  const element = document.createElement("canvas");
  element.width = Math.round(width);
  element.height = Math.round(height);
  element.style.width = `${Math.round(width)}px`;
  element.style.height = `${Math.round(height)}px`;
  return element;
}

function meshCell(animId: string, faceId: ExpressionId, t: number) {
  const element = canvas(size, size);
  const ctx = element.getContext("2d")!;
  drawMesh(ctx, meshFrame(animId, faceId, t), ink, null);
  return element;
}

const legacyLayers = new Map<number, OffscreenCanvas>();
function legacyCell(state: StateId, expression: ExpressionId, t: number) {
  const element = canvas(size, size);
  const ctx = element.getContext("2d")!;
  const scale = size / (DEMI_VIEWBOX * 2);
  let layer = legacyLayers.get(size);
  if (!layer) legacyLayers.set(size, (layer = new OffscreenCanvas(size, size)));
  const engine = new BotEngine(
    RAYON,
    state,
    SHAPE_BY_ID.get("inkling-splash")?.radii ?? null,
    EXPRESSION_BY_ID.get(expression) ?? null,
  );
  const frame = engine.sample(t);
  ctx.setTransform(scale, 0, 0, scale, size / 2, size / 2);
  drawFigure(ctx, layer, frame, ink);
  return element;
}

function row(label: string, cells: HTMLElement[]) {
  const title = document.createElement("h2");
  title.textContent = label;
  const box = document.createElement("div");
  box.className = size <= 60 ? "row big" : "row";
  for (const cell of cells) {
    const holder = document.createElement("div");
    holder.className = "cell";
    if (size <= 60) {
      cell.style.width = "160px";
      cell.style.height = "160px";
    }
    holder.append(cell);
    box.append(holder);
  }
  return [title, box];
}

const root = document.getElementById("root")!;

/** Times to sample, per row: the product states on their own clock, extremes on the beat that matters. */
const PRODUCT: [label: string, mesh: string, legacy: StateId, face: ExpressionId][] = [
  ["drift (rest)", "drift", "inkling-drift", "neutre"],
  ["notify (busy)", "notify", "notify", "neutre"],
  ["sad (capture failed)", "idle", "idle", "triste"],
  ["sway (reduced motion)", "sway", "inkling-sway", "neutre"],
  ["welcome 6.2 s beat", "welcome", "inkling-drift-faced", "neutre"],
];
const EXTREMES: [string, string, ExpressionId, number[]][] = [
  ["explosion", "explosion", "neutre", [0, 0.45, 0.62, 0.8, 1.0, 1.35]],
  ["droop", "droop", "triste", [0, 1.4, 2.6, 3.6, 4.6, 5.6]],
  ["puddle (new state)", "puddle", "moue", [0, 1.5, 3, 4.5, 6, 7.5]],
];
void REST_GAZE;

if (kind === "mesh") {
  for (const [label, anim, , face] of PRODUCT) {
    const duration = ANIMS[anim]!.duration;
    const times = [0, 0.2, 0.4, 0.6, 0.8].map((k) => k * duration);
    root.append(
      ...row(
        label,
        times.map((t) => meshCell(anim, face, t)),
      ),
    );
  }
  for (const [label, anim, face, times] of EXTREMES)
    root.append(
      ...row(
        label,
        times.map((t) => meshCell(anim, face, t)),
      ),
    );
} else {
  for (const [label, meshAnim, state, face] of PRODUCT) {
    for (const t of [1.3, 2.5]) {
      root.append(...row(`${label} — shipped, t=${t}`, [legacyCell(state, face, t)]));
      root.append(...row(`${label} — mesh, t=${t}`, [meshCell(meshAnim, face, t)]));
    }
  }
}

requestAnimationFrame(() =>
  requestAnimationFrame(() => ((window as unknown as { ready: true }).ready = true)),
);
