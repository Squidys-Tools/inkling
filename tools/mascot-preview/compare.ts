/**
 * Side-by-side reference: the old canvas engine above, the ink field below, at
 * the sizes the product uses. Runs in Electron (real WebGL2, SwiftShader here)
 * via `capture.cjs`, and returns the sheet as a data URL.
 */
import { BotEngine } from "../../apps/renderer/src/mascot/bot/engine.ts";
import { EXPRESSION_BY_ID } from "../../apps/renderer/src/mascot/bot/expressions.ts";
import { RAYON } from "../../apps/renderer/src/mascot/bot/repere.ts";
import { SHAPE_BY_ID } from "../../apps/renderer/src/mascot/bot/skins.ts";
import { drawEyes, drawFigure } from "../../apps/renderer/src/mascot/draw.ts";
import { FACES, STATE_BY_ID } from "../../apps/renderer/src/mascot/field/animations.ts";
import { FieldCanvas } from "../../apps/renderer/src/mascot/field/canvas.ts";
import { evaluate } from "../../apps/renderer/src/mascot/field/evaluate.ts";

type Case = {
  label: string;
  size: number;
  state: string;
  oldState: string;
  expression: string;
  oldExpression: string;
  t: number;
  /** the search field's crop instead of the whole figure */
  eyes?: boolean;
};

const cases: Case[] = [
  {
    label: "drift 40",
    size: 40,
    state: "inkling-drift",
    oldState: "inkling-drift",
    expression: "drift",
    oldExpression: "neutre",
    t: 0,
  },
  {
    label: "drift 40",
    size: 40,
    state: "inkling-drift",
    oldState: "inkling-drift",
    expression: "drift",
    oldExpression: "neutre",
    t: 3.1,
  },
  {
    label: "drift 160",
    size: 160,
    state: "inkling-drift",
    oldState: "inkling-drift",
    expression: "drift",
    oldExpression: "neutre",
    t: 0,
  },
  {
    label: "drift 160",
    size: 160,
    state: "inkling-drift",
    oldState: "inkling-drift",
    expression: "drift",
    oldExpression: "neutre",
    t: 3.1,
  },
  {
    label: "drift 344",
    size: 344,
    state: "inkling-drift",
    oldState: "inkling-drift",
    expression: "drift",
    oldExpression: "neutre",
    t: 0,
  },
  {
    label: "notify 160",
    size: 160,
    state: "notify",
    oldState: "notify",
    expression: "notify",
    oldExpression: "neutre",
    t: 1.2,
  },
  {
    label: "sad 160",
    size: 160,
    state: "idle",
    oldState: "idle",
    expression: "triste",
    oldExpression: "triste",
    t: 1.2,
  },
  {
    label: "attentif 160",
    size: 160,
    state: "idle",
    oldState: "idle",
    expression: "attentif",
    oldExpression: "attentif",
    t: 1.2,
  },
  {
    label: "curieux 160",
    size: 160,
    state: "idle",
    oldState: "idle",
    expression: "curieux",
    oldExpression: "curieux",
    t: 1.2,
  },
  {
    label: "sway 160",
    size: 160,
    state: "inkling-sway",
    oldState: "inkling-sway",
    expression: "neutre",
    oldExpression: "neutre",
    t: 1.5,
  },
  {
    label: "eyes 22",
    size: 22,
    state: "inkling-drift",
    oldState: "inkling-drift",
    expression: "drift",
    oldExpression: "neutre",
    t: 0.4,
    eyes: true,
  },
  {
    label: "eyes 88",
    size: 88,
    state: "inkling-drift",
    oldState: "inkling-drift",
    expression: "drift",
    oldExpression: "neutre",
    t: 0.4,
    eyes: true,
  },
];

const INK = "#e8e4dc";
const PAPER = "#1b1a18";

function oldEyes(expression: string, t: number, width: number, height: number): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d")!;
  const engine = new BotEngine(
    RAYON,
    "inkling-drift" as never,
    SHAPE_BY_ID.get("inkling-splash")?.radii ?? null,
    EXPRESSION_BY_ID.get(expression) ?? null,
  );
  drawEyes(ctx, engine.sample(t), INK);
  return canvas;
}

function oldFrame(state: string, expression: string, t: number, size: number): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext("2d")!;
  const layer = new OffscreenCanvas(size, size);
  const engine = new BotEngine(
    RAYON,
    state as never,
    SHAPE_BY_ID.get("inkling-splash")?.radii ?? null,
    EXPRESSION_BY_ID.get(expression) ?? null,
  );
  drawFigure(ctx, layer, engine.sample(t), { ink: INK, paper: null, notification: "#3193f0" });
  return canvas;
}

function fieldFrame(
  state: string,
  expression: string,
  t: number,
  width: number,
  eyes = false,
): HTMLCanvasElement {
  const height = eyes ? Math.round((width * 80) / 78) : width;
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const painter = new FieldCanvas(canvas, { ink: INK });
  painter.resize(width, height);
  painter.draw(evaluate(STATE_BY_ID.get(state)!, { t, face: FACES[expression]!, eyesOnly: eyes }));
  // Copy while the buffer is live, then release the context: a page may only
  // hold a handful of WebGL contexts at once.
  const copy = document.createElement("canvas");
  copy.width = width;
  copy.height = height;
  copy.getContext("2d")!.drawImage(canvas, 0, 0);
  painter.dispose();
  return copy;
}

function label(ctx: CanvasRenderingContext2D, text: string, x: number, y: number) {
  ctx.fillStyle = "#8a857c";
  ctx.font = "12px ui-sans-serif, system-ui, sans-serif";
  ctx.fillText(text, x, y);
}

export function buildSheet(): string {
  const columns = cases.length;
  const cell = 360;
  const rowH = 400;
  const width = cell * columns;
  const height = rowH * 2 + 40;
  const sheet = document.createElement("canvas");
  sheet.width = width;
  sheet.height = height;
  const ctx = sheet.getContext("2d")!;
  ctx.fillStyle = PAPER;
  ctx.fillRect(0, 0, width, height);
  label(ctx, "current main — canvas 2D engine", 12, 20);
  label(ctx, "prototype — GPU ink field", 12, rowH + 20);
  cases.forEach((test, i) => {
    const x = i * cell;
    const height = test.eyes ? Math.round((test.size * 80) / 78) : test.size;
    ctx.save();
    ctx.translate(x + (cell - test.size) / 2, 40);
    ctx.drawImage(
      test.eyes
        ? oldEyes(test.oldExpression, test.t, test.size, height)
        : oldFrame(test.oldState, test.oldExpression, test.t, test.size),
      0,
      0,
    );
    ctx.restore();
    ctx.save();
    ctx.translate(x + (cell - test.size) / 2, rowH + 40);
    ctx.drawImage(fieldFrame(test.state, test.expression, test.t, test.size, test.eyes), 0, 0);
    ctx.restore();
    label(ctx, test.label, x + 12, rowH * 2 + 22);
  });
  return sheet.toDataURL("image/png");
}

export function probeEyes(): string {
  const canvas = document.createElement("canvas");
  canvas.width = 88;
  canvas.height = 90;
  const painter = new FieldCanvas(canvas, { ink: "#ffffff" });
  painter.resize(88, 90);
  const frame = evaluate(STATE_BY_ID.get("inkling-drift")!, {
    t: 0.4,
    face: FACES.drift!,
    eyesOnly: true,
  });
  painter.draw(frame);
  const ctx = canvas.getContext("webgl2")!;
  const gl2 = canvas.getContext("webgl2")!;
  const pixels = new Uint8Array(88 * 90 * 4);
  gl2.readPixels(0, 0, 88, 90, gl2.RGBA, gl2.UNSIGNED_BYTE, pixels);
  let sum = 0;
  for (let i = 3; i < pixels.length; i += 4) sum += pixels[i]!;
  return JSON.stringify({
    sum,
    view: frame.view,
    eyes: frame.eyes.length,
    ctx: !!ctx,
    err: gl2.getError(),
  });
}

(globalThis as { __buildSheet?: () => string }).__buildSheet = buildSheet;
(globalThis as { __probeEyes?: () => string }).__probeEyes = probeEyes;
