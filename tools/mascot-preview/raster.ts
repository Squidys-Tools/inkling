/**
 * A CPU raster of a field frame, mirroring the fragment shader term for term.
 * It exists to tune the rig without a GPU and to generate the still SVG/PNGs.
 */
import { bodySdf, type FieldFrame } from "../../apps/renderer/src/mascot/field/evaluate.ts";

const NOTIF = [0.19, 0.47, 0.96] as const;

function hex(h: string): [number, number, number] {
  const v = Number.parseInt(h.slice(1), 16);
  return [((v >> 16) & 255) / 255, ((v >> 8) & 255) / 255, (v & 255) / 255];
}

function roundedBox(x: number, y: number, hw: number, hh: number, r: number): number {
  const qx = Math.abs(x) - (hw - r);
  const qy = Math.abs(y) - (hh - r);
  return Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) + Math.min(Math.max(qx, qy), 0) - r;
}

const smoothstep = (a: number, b: number, x: number) => {
  const t = Math.min(1, Math.max(0, (x - a) / (b - a)));
  return t * t * (3 - 2 * t);
};

export function rasterize(
  frame: FieldFrame,
  width: number,
  height: number,
  inkHex: string,
  background: [number, number, number] = [0, 0, 0],
): Uint8Array {
  const ink = hex(inkHex);
  const out = new Uint8Array(width * height * 4);
  const px = (2 * frame.view.halfW) / width;

  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const u = (x + 0.5) / width;
      const v = (y + 0.5) / height;
      const p = [
        frame.view.cx + (u * 2 - 1) * frame.view.halfW,
        frame.view.cy + (v * 2 - 1) * frame.view.halfH,
      ] as const;

      let alpha = 0;
      let dot = 0;
      if (frame.eyesOnly) {
        let m = 0;
        for (const eye of frame.eyes) {
          const dx = p[0] - eye.cx;
          const dy = (p[1] - eye.cy) / Math.max(eye.k, 0.05);
          const la2 = eye.ax * eye.ax + eye.ay * eye.ay;
          const lb2 = eye.bx * eye.bx + eye.by * eye.by;
          const sd =
            roundedBox(
              (dx * eye.ax + dy * eye.ay) / la2,
              (dx * eye.bx + dy * eye.by) / lb2,
              eye.hw,
              eye.hh,
              Math.min(eye.hw, eye.hh),
            ) * Math.min(Math.sqrt(la2), Math.sqrt(lb2));
          m = Math.max(m, 1 - smoothstep(-1.5 * px, 1.5 * px, sd));
        }
        alpha = m * frame.eyeAlpha;
      } else {
        const sd = bodySdf(frame, p[0], p[1]);
        let body = 1 - smoothstep(-1.5 * px, 1.5 * px, sd);
        for (const frag of frame.frags) {
          const dx = p[0] - frag.x;
          const dy = p[1] - frag.y;
          const c = Math.cos(frag.rot);
          const s = Math.sin(frag.rot);
          const lx = (dx * c + dy * s) / (frag.ax * frag.r);
          const ly = (-dx * s + dy * c) / (frag.ay * frag.r);
          const sd = (Math.hypot(lx, ly) - 1) * frag.r * Math.min(frag.ax, frag.ay);
          body = Math.max(body, (1 - smoothstep(-1.5 * px, 1.5 * px, sd)) * frag.alpha);
        }
        for (const eye of frame.eyes) {
          const dx = p[0] - eye.cx;
          const dy = (p[1] - eye.cy) / Math.max(eye.k, 0.05);
          const la2 = eye.ax * eye.ax + eye.ay * eye.ay;
          const lb2 = eye.bx * eye.bx + eye.by * eye.by;
          const sd =
            roundedBox(
              (dx * eye.ax + dy * eye.ay) / la2,
              (dx * eye.bx + dy * eye.by) / lb2,
              eye.hw,
              eye.hh,
              Math.min(eye.hw, eye.hh),
            ) * Math.min(Math.sqrt(la2), Math.sqrt(lb2));
          body *= 1 - (1 - smoothstep(-1.5 * px, 1.5 * px, sd)) * frame.eyeAlpha;
        }
        if (frame.notif) {
          const { x: nx, y: ny, r, notch } = frame.notif;
          body *=
            1 -
            (1 - smoothstep(notch - 1.5 * px, notch + 1.5 * px, Math.hypot(p[0] - nx, p[1] - ny)));
          dot = 1 - smoothstep(r - 1.5 * px, r + 1.5 * px, Math.hypot(p[0] - nx, p[1] - ny));
        }
        alpha = Math.max(body * frame.body.alpha, dot);
      }

      const i = (y * width + x) * 4;
      const color = [
        ink[0] + (NOTIF[0] - ink[0]) * (dot / Math.max(alpha, 1e-4)),
        ink[1] + (NOTIF[1] - ink[1]) * (dot / Math.max(alpha, 1e-4)),
        ink[2] + (NOTIF[2] - ink[2]) * (dot / Math.max(alpha, 1e-4)),
      ] as const;
      out[i] = Math.round((color[0] * alpha + background[0] * (1 - alpha)) * 255);
      out[i + 1] = Math.round((color[1] * alpha + background[1] * (1 - alpha)) * 255);
      out[i + 2] = Math.round((color[2] * alpha + background[2] * (1 - alpha)) * 255);
      out[i + 3] = 255;
    }
  }
  return out;
}

/** RGBA tiles laid left to right in `cols`, with `gap` pixels of background. */
export function contactSheet(
  tiles: { rgba: Uint8Array; width: number; height: number }[],
  cols: number,
  gap: number,
  background: [number, number, number],
): { rgba: Uint8Array; width: number; height: number } {
  const cellW = Math.max(...tiles.map((t) => t.width));
  const cellH = Math.max(...tiles.map((t) => t.height));
  const rows = Math.ceil(tiles.length / cols);
  const width = cols * cellW + (cols + 1) * gap;
  const height = rows * cellH + (rows + 1) * gap;
  const rgba = new Uint8Array(width * height * 4);
  for (let i = 0; i < width * height; i++) {
    rgba[i * 4] = Math.round(background[0] * 255);
    rgba[i * 4 + 1] = Math.round(background[1] * 255);
    rgba[i * 4 + 2] = Math.round(background[2] * 255);
    rgba[i * 4 + 3] = 255;
  }
  tiles.forEach((tile, i) => {
    const col = i % cols;
    const row = Math.floor(i / cols);
    const ox = gap + col * (cellW + gap);
    const oy = gap + row * (cellH + gap);
    for (let y = 0; y < tile.height; y++) {
      const from = y * tile.width * 4;
      const to = ((oy + y) * width + ox) * 4;
      rgba.set(tile.rgba.subarray(from, from + tile.width * 4), to);
    }
  });
  return { rgba, width, height };
}
