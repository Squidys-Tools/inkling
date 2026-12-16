// The mascot's frame as SVG path text, for the README and installer files written from it.
import type { Frame, FrameEye } from "../../apps/renderer/src/mascot/figure/engine";
import { SAMPLES } from "../../apps/renderer/src/mascot/figure/model";

/** Two decimals: a hundredth of a unit is far below a pixel at any size these files show. */
const r2 = (v: number) => Math.round(v * 100) / 100;

/** The outline as a closed Catmull-Rom curve, each cubic's handles a sixth of the way to the neighbours. */
export function bodyPath(frame: Frame): string {
  const xy = frame.body;
  const tension = 1 / 6;
  let d = `M${r2(xy[0]!)} ${r2(xy[1]!)}`;
  for (let i = 0; i < SAMPLES; i++) {
    const a = 2 * ((i - 1 + SAMPLES) % SAMPLES);
    const b = 2 * i;
    const c = 2 * ((i + 1) % SAMPLES);
    const e = 2 * ((i + 2) % SAMPLES);
    d +=
      `C${r2(xy[b]! + (xy[c]! - xy[a]!) * tension)} ${r2(xy[b + 1]! + (xy[c + 1]! - xy[a + 1]!) * tension)} ` +
      `${r2(xy[c]! - (xy[e]! - xy[b]!) * tension)} ${r2(xy[c + 1]! - (xy[e + 1]! - xy[b + 1]!) * tension)} ` +
      `${r2(xy[c]!)} ${r2(xy[c + 1]!)}`;
  }
  return `${d}Z`;
}

/** An eye's capsule, centred on the origin, before its transform. */
export function eyePath(eye: FrameEye): string {
  const hw = Math.max(eye.w, 0.01) / 2;
  const hh = Math.max(eye.h, 0.01) / 2;
  const r = Math.min(hw, hh);
  return (
    `M${r2(-hw)} ${r2(-hh + r)}` +
    `A${r2(r)} ${r2(r)} 0 0 1 ${r2(-hw + r)} ${r2(-hh)}` +
    `L${r2(hw - r)} ${r2(-hh)}` +
    `A${r2(r)} ${r2(r)} 0 0 1 ${r2(hw)} ${r2(-hh + r)}` +
    `L${r2(hw)} ${r2(hh - r)}` +
    `A${r2(r)} ${r2(r)} 0 0 1 ${r2(hw - r)} ${r2(hh)}` +
    `L${r2(-hw + r)} ${r2(hh)}` +
    `A${r2(r)} ${r2(r)} 0 0 1 ${r2(-hw)} ${r2(hh - r)}Z`
  );
}

/** An eye's transform, as SVG and CSS take it. */
export const eyeMatrix = (eye: FrameEye) => `matrix(${eye.m.map(r2).join(",")})`;
