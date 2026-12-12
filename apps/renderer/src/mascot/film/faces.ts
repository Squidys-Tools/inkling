// Faces are data here, like everything else in a film: a gaze, a split and two
// eye capsules. The engine's catalog is reused where it already says the right
// thing; a new face is a row, not a new expression id wired through the app.

import { EXPRESSIONS, type BotExpression } from "../bot/expressions";
import type { EyeCfg } from "../bot/pose";

interface FaceSpec {
  id: string;
  gaze: { yaw: number; pitch: number; roll: number };
  split: number;
  eyes: [EyeCfg, EyeCfg];
}

const eye = (w: number, h: number, tilt = 0, open = 1): EyeCfg => ({ w, h, tilt, open });

/**
 * NEW EXPRESSION (authored through the film catalog, section "Expressions"):
 * appraising — the eyes pulled wide and tilted in mirror, chin up and to the
 * left, the look of deciding whether something is worth keeping.
 */
const APPRAISING: FaceSpec = {
  id: "appraising",
  gaze: { yaw: 9, pitch: 11, roll: 4 },
  split: 13.5,
  eyes: [eye(0.2, 0.3, 14), eye(0.2, 0.3, -14)],
};

const engineFaces: FaceSpec[] = EXPRESSIONS.map((e) => ({
  id: e.id,
  gaze: e.gaze,
  split: e.split,
  eyes: e.eyes,
}));

const FACES: FaceSpec[] = [...engineFaces, APPRAISING];

export const FACE_BY_ID = new Map(FACES.map((f) => [f.id, f]));

/** The engine takes the same shape; a spec is already one. */
export function faceFor(id: string): BotExpression | null {
  const spec = FACE_BY_ID.get(id);
  if (!spec) return null;
  return {
    id: spec.id as BotExpression["id"],
    gaze: spec.gaze,
    split: spec.split,
    eyes: spec.eyes,
  };
}
