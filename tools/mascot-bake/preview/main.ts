// The authoring preview: scrub any film, watch the live renderer and the baked
// playback side by side, and edit `catalog.ts` / `timeline.ts` to see it hot.
import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { FILM_BY_ID, FILM_ORDER } from "../../../apps/renderer/src/mascot/film/catalog.ts";
import { BakedMascot } from "../../../apps/renderer/src/mascot/film/BakedMascot.tsx";
import {
  renderFrame,
  type Ctx,
  type SurfaceFactory,
} from "../../../apps/renderer/src/mascot/film/render.ts";
import { evaluate, type Film } from "../../../apps/renderer/src/mascot/film/timeline.ts";

const PAINT = { ink: "#1a1a1a", paper: null, notification: "#3b93f0" };
const makeSurface: SurfaceFactory = (width, height) => {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  return { canvas, ctx: canvas.getContext("2d") as unknown as Ctx };
};
const path = (d: string) => new Path2D(d) as never;

const state = {
  film: FILM_ORDER[0] as string,
  t: 0,
  playing: true,
  slow: false,
  onion: false,
  ghost: true,
  size: 320,
};

const el = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const liveCanvas = document.createElement("canvas");
const liveCtx = liveCanvas.getContext("2d") as unknown as Ctx;
const smallCanvas = document.createElement("canvas");
const smallCtx = smallCanvas.getContext("2d") as unknown as Ctx;

function sizeCanvas(c: HTMLCanvasElement, ctx: Ctx, px: number) {
  const ratio = Math.min(2, window.devicePixelRatio || 1);
  if (c.width !== Math.round(px * ratio)) {
    c.width = Math.round(px * ratio);
    c.height = Math.round(px * ratio);
    c.style.width = `${px}px`;
    c.style.height = `${px}px`;
  }
  void ctx;
}

function drawInto(ctx: Ctx, canvas: HTMLCanvasElement, film: Film, t: number, px: number) {
  sizeCanvas(canvas, ctx, px);
  const frame = evaluate(film, t);
  renderFrame(ctx, film, frame, frame.params, PAINT, makeSurface, path, 1);
}

function renderLive() {
  const film = FILM_BY_ID.get(state.film)!;
  drawInto(liveCtx, liveCanvas, film, state.t, state.size);
  drawInto(smallCtx, smallCanvas, film, state.t, 40);
}

function renderOnion() {
  const film = FILM_BY_ID.get(state.film)!;
  if (!state.onion) return;
  for (let i = 3; i >= 1; i--) {
    const frame = evaluate(film, state.t - i * 0.06);
    liveCtx.save();
    liveCtx.globalAlpha = 0.12;
    renderFrame(
      liveCtx,
      film,
      frame,
      frame.params,
      { ...PAINT, ink: "#3b93f0" },
      makeSurface,
      path,
      1,
    );
    liveCtx.restore();
  }
}

function buildFilms() {
  const host = el("films");
  host.replaceChildren();
  for (const id of FILM_ORDER) {
    const film = FILM_BY_ID.get(id)!;
    const button = document.createElement("button");
    button.textContent = `${id}  ·  ${film.duration}s${film.loop ? " ↻" : ""}`;
    button.setAttribute("aria-pressed", String(id === state.film));
    button.onclick = () => {
      state.film = id;
      state.t = 0;
      buildFilms();
      buildTracks();
      mountBaked();
      renderLive();
      updateMeta();
    };
    host.append(button);
  }
}

function buildTracks() {
  const film = FILM_BY_ID.get(state.film)!;
  const host = el("tracks");
  host.replaceChildren();
  const scrub = el<HTMLInputElement>("scrub");
  scrub.max = String(film.duration);
  const rows: { name: string; keys: { t: number; value: string | number }[] }[] = [
    { name: "state", keys: film.tracks.filter((t) => t.target === "state").flatMap((t) => t.keys) },
    {
      name: "face",
      keys: film.tracks.filter((t) => t.target === "expression").flatMap((t) => t.keys),
    },
    ...film.tracks
      .filter((t) => !["state", "expression"].includes(t.target))
      .map((t) => ({ name: t.target, keys: t.keys })),
  ];
  if (!rows.some((r) => r.keys.length)) rows.splice(0, 2);
  for (const row of rows) {
    const wrap = document.createElement("div");
    wrap.className = "track";
    const name = document.createElement("div");
    name.className = "name";
    name.textContent = row.name;
    const lane = document.createElement("div");
    lane.className = "lane";
    for (const key of row.keys) {
      const dot = document.createElement("div");
      dot.className = "key";
      dot.style.left = `${(key.t / film.duration) * 100}%`;
      dot.title = `${key.t}s → ${key.value}`;
      lane.append(dot);
    }
    const head = document.createElement("div");
    head.className = "playhead";
    lane.append(head);
    lane.onclick = (event) => {
      const rect = lane.getBoundingClientRect();
      state.t = ((event.clientX - rect.left) / rect.width) * film.duration;
      renderLive();
      renderOnion();
      scrub.value = String(state.t);
      updatePlayheads();
    };
    wrap.append(name, lane);
    host.append(wrap);
  }
  updatePlayheads();
}

function updatePlayheads() {
  const film = FILM_BY_ID.get(state.film)!;
  for (const lane of document.querySelectorAll<HTMLElement>(".lane")) {
    const head = lane.querySelector<HTMLElement>(".playhead");
    if (head) head.style.left = `${(state.t / film.duration) * 100}%`;
  }
}

function updateMeta() {
  const film = FILM_BY_ID.get(state.film)!;
  const frame = evaluate(film, state.t);
  el("meta").textContent =
    `t=${state.t.toFixed(2)}s / ${film.duration}s · state=${frame.state} · face=${frame.expression} · ${
      Object.entries(frame.params)
        .filter(([, v]) => v !== 0 && v !== 1)
        .map(([k, v]) => `${k}=${v.toFixed(2)}`)
        .join(" ") || "no params"
    }`;
}

function mountBaked() {
  const host = el("bakedWrap");
  host.replaceChildren();
  const id = state.film;
  if (
    !["calm", "busy", "sad", "still", "hero", "welcome", "explosion", "droopy", "tide"].includes(id)
  )
    return;
  const root = createRoot(host);
  root.render(createElement(BakedMascot, { film: id, size: state.size, follow: id === "hero" }));
}

let last = performance.now();
function tick(now: number) {
  requestAnimationFrame(tick);
  const dt = (now - last) / 1000;
  last = now;
  if (state.playing) {
    const film = FILM_BY_ID.get(state.film)!;
    state.t = (state.t + dt * (state.slow ? 0.25 : 1)) % film.duration;
    el<HTMLInputElement>("scrub").value = String(state.t);
    renderLive();
    renderOnion();
    updatePlayheads();
    updateMeta();
  }
}

function setupControls() {
  el("liveWrap").append(liveCanvas, smallCanvas);
  liveCanvas.style.marginRight = "24px";
  el<HTMLInputElement>("scrub").oninput = (event) => {
    const film = FILM_BY_ID.get(state.film)!;
    state.t = Number((event.target as HTMLInputElement).value) % film.duration;
    state.playing = false;
    el("play").textContent = "Play";
    renderLive();
    renderOnion();
    updatePlayheads();
    updateMeta();
  };
  el("play").onclick = () => {
    state.playing = !state.playing;
    el("play").textContent = state.playing ? "Pause" : "Play";
  };
  el<HTMLInputElement>("slow").onchange = (event) =>
    (state.slow = (event.target as HTMLInputElement).checked);
  el<HTMLInputElement>("onion").onchange = (event) => {
    state.onion = (event.target as HTMLInputElement).checked;
    renderLive();
    renderOnion();
  };
  el<HTMLInputElement>("ghost").onchange = (event) => {
    state.ghost = (event.target as HTMLInputElement).checked;
    el("bakedWrap").style.display = state.ghost ? "" : "none";
  };
  window.addEventListener("keydown", (event) => {
    if (event.code === "Space") {
      event.preventDefault();
      el<HTMLButtonElement>("play").click();
    }
    if (event.code === "ArrowRight")
      state.t = Math.min(FILM_BY_ID.get(state.film)!.duration, state.t + 1 / 30);
    if (event.code === "ArrowLeft") state.t = Math.max(0, state.t - 1 / 30);
    if (event.code.startsWith("Arrow")) {
      renderLive();
      renderOnion();
      updatePlayheads();
      updateMeta();
    }
  });
}

buildFilms();
buildTracks();
setupControls();
mountBaked();
renderLive();
updateMeta();
requestAnimationFrame(tick);

if (import.meta.hot) import.meta.hot.accept(() => location.reload());
