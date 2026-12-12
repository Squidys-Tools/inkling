/**
 * The mascot authoring lab. Plays any anim from `mesh/data.ts` on a canvas at
 * any size, scrubs its own clock, applies ¼ speed and onion skin, and hot-swaps
 * the data module when it is edited — no Electron restart, no app rebuild.
 */
import { ANIMS, FACES, type ExpressionId } from "../../../apps/renderer/src/mascot/mesh/data.ts";
import { buildFrame } from "../../../apps/renderer/src/mascot/mesh/geometry.ts";
import {
  concreteFace,
  readBody,
  type Anim,
  type FaceData,
} from "../../../apps/renderer/src/mascot/mesh/rig.ts";
import { drawMesh, type Ink } from "../../../apps/renderer/src/mascot/mesh/render.ts";
import { liveliness } from "../../../apps/renderer/src/mascot/bot/face.ts";

let anims: Record<string, Anim> = ANIMS;
let faces: Record<string, FaceData> = FACES;

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const stage = $<HTMLCanvasElement>("stage");
const small = $<HTMLCanvasElement>("small");
const stateSelect = $<HTMLSelectElement>("state");
const faceSelect = $<HTMLSelectElement>("face");
const sizeInput = $<HTMLInputElement>("size");
const timeInput = $<HTMLInputElement>("time");
const readout = $<HTMLOutputElement>("readout");
const playButton = $<HTMLButtonElement>("play");
const slowInput = $<HTMLInputElement>("slow");
const onionInput = $<HTMLInputElement>("onion");
const reducedInput = $<HTMLInputElement>("reduced");
const tracks = $<HTMLDivElement>("tracks");

const paint: Ink = { ink: "#141210", paper: null, notification: "#3b93f0" };

let playing = true;
let clock = 0;
let last = 0;
const query = new URLSearchParams(location.search);
let state = query.get("state") ?? "drift";
let face = (query.get("face") ?? "neutre") as ExpressionId;

for (const id of Object.keys(anims)) stateSelect.add(new Option(id, id));
for (const id of Object.keys(faces)) faceSelect.add(new Option(id, id));
if (!anims[state]) state = "drift";
if (!faces[face]) face = "neutre";
stateSelect.value = state;
faceSelect.value = face;
if (query.get("size")) sizeInput.value = query.get("size")!;

function current(): Anim {
  return anims[state] ?? anims.drift!;
}

function duration() {
  return current().duration || 1;
}

function frameAt(t: number) {
  const anim = current();
  const resolved = anim.baseFace
    ? concreteFace(faces[face] ?? faces.neutre!)
    : concreteFace(anim.face ?? faces.neutre!);
  const life = liveliness(t, {});
  const body = readBody(anim.body, t);
  return {
    frame: buildFrame(
      anim,
      { ...body, sy: body.sy * life.breath },
      resolved,
      anim.baseFace ? face : "none",
      {
        yaw: resolved.gaze.yaw + life.dYaw,
        pitch: resolved.gaze.pitch + life.dPitch,
        roll: resolved.gaze.roll + life.dRoll,
      },
      life.lid,
      { x: life.driftX, y: life.driftY },
      t,
    ),
    resolved,
  };
}

function sizeCanvas(canvas: HTMLCanvasElement, css: number) {
  const ratio = window.devicePixelRatio || 1;
  canvas.width = Math.round(css * ratio);
  canvas.height = Math.round(css * ratio);
  canvas.style.width = `${css}px`;
  canvas.style.height = `${css}px`;
}

function draw(target: HTMLCanvasElement, css: number, t: number, onion: boolean) {
  sizeCanvas(target, css);
  const ctx = target.getContext("2d")!;
  ctx.clearRect(0, 0, target.width, target.height);
  if (onion) {
    const { frame } = frameAt(Math.max(0, t - 0.12));
    ctx.globalAlpha = 0.22;
    drawMesh(ctx, frame, paint, null);
    ctx.globalAlpha = 1;
  }
  const { frame, resolved } = frameAt(t);
  drawMesh(ctx, frame, paint, null);
  readout.textContent = `t ${t.toFixed(2)} / ${duration().toFixed(2)}s · ${frame.partCount} part${frame.partCount === 1 ? "" : "s"} · ${frame.holeCount} eye${frame.holeCount === 1 ? "" : "s"} · moved ${frame.moved.toFixed(1)} · ${resolved.gaze.yaw.toFixed(0)}°,${resolved.gaze.pitch.toFixed(0)}°`;
}

function drawTracks() {
  tracks.replaceChildren();
  const blob = current().body;
  const channels: [
    string,
    { keys: readonly (readonly [number, number, string?])[] } | number | undefined,
  ][] = [
    ["droop", blob?.droop],
    ["drip", blob?.drip],
    ["scale x", blob?.squash?.x],
    ["scale y", blob?.squash?.y],
    ["lean", blob?.lean],
  ];
  for (const [name, channel] of channels) {
    if (!channel) continue;
    const row = document.createElement("div");
    row.className = "track";
    const label = document.createElement("span");
    label.textContent = name;
    const canvas = document.createElement("canvas");
    canvas.width = 220;
    canvas.height = 26;
    const ctx = canvas.getContext("2d")!;
    ctx.strokeStyle = "#c9c2b1";
    ctx.beginPath();
    ctx.moveTo(0, 24);
    ctx.lineTo(220, 24);
    ctx.stroke();
    if (typeof channel !== "number") {
      const keys = channel.keys;
      const span = duration();
      ctx.strokeStyle = "#141210";
      ctx.beginPath();
      keys.forEach(([time, value], index) => {
        const x = (time / span) * 220;
        const y = 22 - Math.max(0, Math.min(1, value)) * 20;
        if (index === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      });
      ctx.stroke();
      for (const [time, value] of keys) {
        const x = (time / span) * 220;
        const y = 22 - Math.max(0, Math.min(1, value)) * 20;
        ctx.fillStyle = "#141210";
        ctx.fillRect(x - 1.5, y - 1.5, 3, 3);
      }
    }
    row.append(label, canvas);
    tracks.append(row);
  }
}

function render() {
  draw(stage, Number(sizeInput.value), clock, onionInput.checked);
  draw(small, Number(sizeInput.value) >= 60 ? 40 : 24, clock, false);
}

function loop(ms: number) {
  const elapsed = last ? Math.min(ms - last, 64) / 1000 : 0;
  last = ms;
  if (playing) {
    clock = (clock + elapsed * (slowInput.checked ? 0.25 : 1)) % duration();
    timeInput.value = String(clock / duration());
  }
  if (!reducedInput.checked) render();
  requestAnimationFrame(loop);
}

stateSelect.addEventListener("change", () => {
  state = stateSelect.value;
  clock = 0;
  const anim = current();
  if (!anim.baseFace && anim.face) faceSelect.value = "neutre";
  drawTracks();
  render();
});
faceSelect.addEventListener("change", () => {
  face = faceSelect.value as ExpressionId;
  render();
});
sizeInput.addEventListener("input", render);
timeInput.addEventListener("input", () => {
  playing = false;
  playButton.textContent = "play";
  clock = Number(timeInput.value) * duration();
  render();
});
playButton.addEventListener("click", () => {
  playing = !playing;
  playButton.textContent = playing ? "pause" : "play";
});
slowInput.addEventListener("change", render);
onionInput.addEventListener("change", render);
reducedInput.addEventListener("change", render);

drawTracks();
render();
requestAnimationFrame(loop);

// Hot-reload the animation data: the module is re-evaluated and the lab picks up
// the new library in place, keeping the current state, face and clock.
if (import.meta.hot) {
  import.meta.hot.accept("../../../apps/renderer/src/mascot/mesh/data.ts", (module) => {
    if (!module) return;
    const next = module as { ANIMS: Record<string, Anim>; FACES: Record<string, FaceData> };
    anims = next.ANIMS;
    faces = next.FACES;
    if (!anims[state]) state = Object.keys(anims)[0]!;
    drawTracks();
    render();
  });
  import.meta.hot.accept("../../../apps/renderer/src/mascot/mesh/rig.ts", () => location.reload());
}
