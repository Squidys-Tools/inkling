/**
 * The render strips: every state, both extremes, the new state and the new
 * expression, at 40px and at hero size. Drawn by the real shader in Electron
 * (`tools/mascot-preview/capture.cjs`), so these are the pixels the app ships.
 */
import { FACES, STATE_BY_ID } from "../../apps/renderer/src/mascot/field/animations.ts";
import { FieldCanvas } from "../../apps/renderer/src/mascot/field/canvas.ts";
import { evaluate, type FieldFrame } from "../../apps/renderer/src/mascot/field/evaluate.ts";

const INK = "#e8e4dc";
const PAPER = "#1b1a18";

type Row = { label: string; frames: FieldFrame[] };

function framesOf(stateId: string, face: string, times: number[], eyesOnly = false): Row {
  const state = STATE_BY_ID.get(stateId)!;
  return {
    label: eyesOnly ? `${stateId} · eyes` : `${stateId} (${face})`,
    frames: times.map((t) => evaluate(state, { t, face: FACES[face]!, eyesOnly })),
  };
}

function draw(frame: FieldFrame, size: number, eyesOnly: boolean): HTMLCanvasElement {
  const height = eyesOnly ? Math.round((size * 80) / 78) : size;
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = height;
  const painter = new FieldCanvas(canvas, { ink: INK });
  painter.resize(size, height);
  painter.draw(frame);
  const copy = document.createElement("canvas");
  copy.width = size;
  copy.height = height;
  copy.getContext("2d")!.drawImage(canvas, 0, 0);
  painter.dispose();
  return copy;
}

function sheet(rows: Row[], size: number, columns: number, zoom: number, eyesRow = false) {
  const cellW = size * zoom;
  const cellH = Math.round(((eyesRow ? (size * 80) / 78 : size) || size) * zoom);
  const labelW = 190;
  const gap = 10;
  const width = labelW + gap + columns * (cellW + gap);
  const height = gap + rows.length * (cellH + gap + 18);
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d")!;
  ctx.fillStyle = PAPER;
  ctx.fillRect(0, 0, width, height);
  ctx.font = "12px ui-sans-serif, system-ui, sans-serif";
  rows.forEach((row, r) => {
    const y = gap + r * (cellH + gap + 18);
    ctx.fillStyle = "#8a857c";
    ctx.fillText(row.label, 12, y + cellH / 2);
    row.frames.slice(0, columns).forEach((frame, c) => {
      const tile = draw(frame, size, row.label.endsWith("eyes"));
      const x = labelW + gap + c * (cellW + gap);
      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(tile, x, y, cellW, cellH);
    });
  });
  return canvas.toDataURL("image/png");
}

export function buildSheets(): Record<string, string> {
  const product = [
    framesOf("inkling-drift", "drift", [0, 4, 8, 12, 16, 20]),
    framesOf("notify", "notify", [0.1, 0.3, 0.6, 1.0, 1.6, 2.1]),
    framesOf("idle", "triste", [0, 0.4, 0.8, 1.2, 1.8, 2.3]),
    framesOf("inkling-sway", "neutre", [0, 1, 2, 3, 4, 5]),
    framesOf("inkling-drift-faced", "curieux", [0, 4, 8, 12, 16, 20]),
  ];
  const extras = [
    framesOf("inkling-pulse", "neutre", [0, 0.12, 0.34, 0.46, 0.72, 1.2]),
    framesOf("idle", "entete", [0, 0.4, 0.8, 1.2, 1.8, 2.3]),
    framesOf("explosion", "shock", [0.05, 0.2, 0.35, 0.55, 0.8, 1.05]),
    framesOf("droopy", "triste", [0, 0.5, 1.0, 1.6, 2.6, 4.2]),
    framesOf("inkling-drift", "drift", [0.4, 6, 10, 14, 18, 22], true),
  ];
  return {
    "states-40.png": sheet([...product, ...extras], 40, 6, 4),
    "states-hero.png": sheet([...product, ...extras], 172, 6, 1),
    "explosion-hero.png": sheet(
      [framesOf("explosion", "shock", [0.05, 0.18, 0.3, 0.45, 0.6, 0.75, 0.9, 1.05])],
      172,
      8,
      1,
    ),
    "droopy-hero.png": sheet(
      [framesOf("droopy", "triste", [0, 0.4, 0.8, 1.2, 2.0, 3.2, 4.4, 5.6])],
      172,
      8,
      1,
    ),
  };
}

(globalThis as { __buildSheets?: () => Record<string, string> }).__buildSheets = buildSheets;
