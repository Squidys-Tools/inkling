/**
 * The mascot authoring preview. Plays any state, scrubs time, toggles slow
 * motion and onion skin, and hot-swaps the animation data when you edit it.
 * `bun run mascot:preview`, then open the printed URL.
 */
import { FieldCanvas } from "../../apps/renderer/src/mascot/field/canvas.ts";
import { evaluate, type FieldFrame } from "../../apps/renderer/src/mascot/field/evaluate.ts";
import type { Face, StateData } from "../../apps/renderer/src/mascot/field/types.ts";
import { FACES, STATES } from "./data.ts";

let states: StateData[] = STATES;
let faces: Record<string, Face> = FACES;

const ui = {
  stage: document.querySelector<HTMLDivElement>("#stage")!,
  ghosts: document.querySelector<HTMLDivElement>("#ghosts")!,
  fields: document.querySelector<HTMLDivElement>("#fields")!,
  scrub: document.querySelector<HTMLInputElement>("#scrub")!,
  clock: document.querySelector<HTMLSpanElement>("#clock")!,
  face: document.querySelector<HTMLSelectElement>("#face")!,
  size: document.querySelector<HTMLSelectElement>("#size")!,
  speed: document.querySelector<HTMLSelectElement>("#speed")!,
  onion: document.querySelector<HTMLInputElement>("#onion")!,
  play: document.querySelector<HTMLButtonElement>("#play")!,
  look: document.querySelector<HTMLInputElement>("#look")!,
};

const params = new URLSearchParams(location.search);
let stateId = params.get("state") ?? "inkling-drift";
let faceId = params.get("face") ?? "neutre";
let size = Number(params.get("size") ?? 240);
let speed = 1;
let playing = true;
let onion = false;
let lookOn = params.get("look") === "1";
let clock = Number(params.get("t") ?? 0);

const GHOSTS = 4;

const ink = "#1a1a1a";
let painter: FieldCanvas | null = null;
const ghostPainters: FieldCanvas[] = [];

function state(): StateData {
  return states.find((s) => s.id === stateId) ?? states[0]!;
}

function frameAt(t: number): FieldFrame {
  return evaluate(state(), { t, face: faces[faceId] ?? faces.neutre!, look: lookOn ? look : null });
}

const look = { yaw: 18, pitch: 8, mix: 1, wander: 0.35 };

function resize() {
  const canvas = ui.stage.querySelector("canvas")!;
  canvas.width = size;
  canvas.height = size;
  painter = new FieldCanvas(canvas, { ink });
  painter.resize(size, size);
  ui.ghosts.replaceChildren();
  ghostPainters.length = 0;
  for (let i = 0; i < GHOSTS; i++) {
    const ghost = document.createElement("canvas");
    ghost.width = size;
    ghost.height = size;
    ghost.style.width = `${size}px`;
    ghost.style.height = `${size}px`;
    ghost.style.opacity = `${0.16 * (1 - i / GHOSTS)}`;
    ui.ghosts.append(ghost);
    const p = new FieldCanvas(ghost, { ink });
    p.resize(size, size);
    ghostPainters.push(p);
  }
}

function draw() {
  if (!painter) return;
  painter.draw(frameAt(clock));
  if (onion) {
    const duration = state().duration;
    ghostPainters.forEach((ghost, i) => {
      const t = Math.max(0, clock - (duration / 24) * (i + 1));
      ghost.draw(frameAt(t));
    });
  } else {
    for (const ghost of ghostPainters) {
      ghost.canvas.getContext("webgl2")?.clear(0x4000);
    }
  }
  ui.clock.textContent = `${clock.toFixed(2)} / ${state().duration.toFixed(2)} s`;
  ui.scrub.value = String(Math.min(1, clock / state().duration));
  ui.scrub.max = String(state().duration);
  ui.scrub.step = "0.01";
  ui.scrub.value = String(Math.min(clock, state().duration));
}

let last = 0;
function tick(ms: number) {
  const elapsed = last ? Math.min(ms - last, 64) : 0;
  last = ms;
  if (playing) {
    clock += (elapsed / 1000) * speed;
    const duration = state().duration;
    if (clock > duration) clock = clock % duration;
  }
  draw();
  requestAnimationFrame(tick);
}

function renderFields() {
  ui.fields.replaceChildren(
    ...states.map((s) => {
      const button = document.createElement("button");
      button.textContent = s.id;
      button.className = s.id === stateId ? "chip active" : "chip";
      button.onclick = () => {
        stateId = s.id;
        clock = 0;
        history.replaceState(null, "", `?state=${s.id}&face=${faceId}&size=${size}`);
        renderFields();
      };
      return button;
    }),
  );
}

function renderFaces() {
  const ids = Object.keys(faces);
  ui.face.replaceChildren(
    ...ids.map((id) => {
      const option = document.createElement("option");
      option.value = id;
      option.textContent = id;
      option.selected = id === faceId;
      return option;
    }),
  );
}

ui.face.onchange = () => {
  faceId = ui.face.value;
};
ui.size.onchange = () => {
  size = Number(ui.size.value);
  resize();
};
ui.speed.onchange = () => {
  speed = Number(ui.speed.value);
};
ui.onion.onchange = () => {
  onion = ui.onion.checked;
};
ui.look.onchange = () => {
  lookOn = ui.look.checked;
};
ui.play.onclick = () => {
  playing = !playing;
  ui.play.textContent = playing ? "Pause" : "Play";
};
ui.scrub.oninput = () => {
  clock = Number(ui.scrub.value);
  playing = false;
  ui.play.textContent = "Play";
};

ui.fields.id = "state-buttons";
ui.size.value = String(size);
ui.look.checked = lookOn;
renderFields();
renderFaces();
resize();
requestAnimationFrame(tick);

if (import.meta.hot) {
  import.meta.hot.accept("./data.ts", (mod) => {
    if (!mod) return;
    states = mod.STATES;
    faces = mod.FACES;
    renderFields();
    renderFaces();
    draw();
  });
}
