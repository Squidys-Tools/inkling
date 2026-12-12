// The prototype's one switch, off by default: `localStorage["inkling.inkField"]
// = "1"` or `globalThis.__INKLING_INK_FIELD__ = true` renders every mascot
// surface in the app and on the site through the ink field.
function fieldMascotEnabled(): boolean {
  const flag = (globalThis as { __INKLING_INK_FIELD__?: unknown }).__INKLING_INK_FIELD__;
  if (flag === true || flag === "1") return true;
  if (flag === false) return false;
  if (typeof localStorage === "undefined") return false;
  try {
    return localStorage.getItem("inkling.inkField") === "1";
  } catch {
    return false;
  }
}

let probe: boolean | null = null;

/** Whether this machine can actually make a WebGL2 context (no GPU, no SwiftShader: no). */
function fieldWebgl2(): boolean {
  if (probe !== null) return probe;
  if (typeof document === "undefined") return false;
  try {
    const canvas = document.createElement("canvas");
    const gl = canvas.getContext("webgl2");
    probe = gl !== null;
    gl?.getExtension("WEBGL_lose_context")?.loseContext();
  } catch {
    probe = false;
  }
  return probe;
}

/** The flag and a context to draw with. */
export function fieldMascotUsable(): boolean {
  return fieldMascotEnabled() && fieldWebgl2();
}
