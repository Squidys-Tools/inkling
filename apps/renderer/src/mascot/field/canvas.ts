/**
 * One WebGL2 pass per frame. No readback, no state of its own beyond the last
 * uploaded rig: the canvas keeps whatever it last drew when nothing changes,
 * which is what makes the resting figure free.
 */
import type { FieldFrame } from "./evaluate.ts";
import { FRAGMENT, MAX_DRIPS, MAX_EYES, MAX_FRAGS, MAX_TERMS, VERTEX } from "./shader.ts";

type Context = WebGL2RenderingContext;

const NOTIF = [0.19, 0.47, 0.96] as const;

function compile(gl: Context, type: number, source: string): WebGLShader {
  const shader = gl.createShader(type);
  if (!shader) throw new Error("ink field: no shader");
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    throw new Error(`ink field: ${gl.getShaderInfoLog(shader) ?? "shader failed"}`);
  }
  return shader;
}

function link(gl: Context): WebGLProgram {
  const program = gl.createProgram();
  if (!program) throw new Error("ink field: no program");
  gl.attachShader(program, compile(gl, gl.VERTEX_SHADER, VERTEX));
  gl.attachShader(program, compile(gl, gl.FRAGMENT_SHADER, FRAGMENT));
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    throw new Error(`ink field: ${gl.getProgramInfoLog(program) ?? "link failed"}`);
  }
  return program;
}

function hexToRgb(hex: string): [number, number, number] {
  const v = Number.parseInt(hex.slice(1), 16);
  return [((v >> 16) & 255) / 255, ((v >> 8) & 255) / 255, (v & 255) / 255];
}

const floatCache = new Map<string, Float32Array>();
function scratch(key: string, length: number): Float32Array {
  let out = floatCache.get(key);
  if (!out || out.length < length) {
    out = new Float32Array(length);
    floatCache.set(key, out);
  }
  return out;
}

export class FieldCanvas {
  private readonly gl: Context;
  private readonly program: WebGLProgram;
  private readonly uniforms = new Map<string, WebGLUniformLocation | null>();
  private ink: [number, number, number] = [0.1, 0.1, 0.1];

  constructor(
    readonly canvas: HTMLCanvasElement | OffscreenCanvas,
    options: { ink?: string } = {},
  ) {
    const gl = canvas.getContext("webgl2", {
      alpha: true,
      premultipliedAlpha: true,
      antialias: false,
      depth: false,
      stencil: false,
      preserveDrawingBuffer: false,
      powerPreference: "low-power",
    });
    if (!gl) throw new Error("ink field: no webgl2");
    this.gl = gl;
    this.program = link(gl);
    gl.useProgram(this.program);
    gl.disable(gl.DEPTH_TEST);
    gl.disable(gl.BLEND);
    gl.clearColor(0, 0, 0, 0);
    if (options.ink) this.ink = hexToRgb(options.ink);
  }

  resize(width: number, height: number) {
    const { canvas } = this;
    if (canvas.width === width && canvas.height === height) return;
    canvas.width = width;
    canvas.height = height;
  }

  private uniform(name: string) {
    if (!this.uniforms.has(name)) {
      this.uniforms.set(name, this.gl.getUniformLocation(this.program, name));
    }
    return this.uniforms.get(name) ?? null;
  }

  draw(frame: FieldFrame, ink?: string) {
    if (ink) this.ink = hexToRgb(ink);
    const gl = this.gl;
    const { width, height } = this.canvas;
    if (width === 0 || height === 0) return;
    gl.viewport(0, 0, width, height);

    gl.uniform2f(this.uniform("uSize"), width, height);
    gl.uniform4f(
      this.uniform("uView"),
      frame.view.cx,
      frame.view.cy,
      frame.view.halfW,
      frame.view.halfH,
    );
    gl.uniform3f(this.uniform("uInk"), this.ink[0], this.ink[1], this.ink[2]);
    gl.uniform3f(this.uniform("uNotifColor"), NOTIF[0], NOTIF[1], NOTIF[2]);
    gl.uniform1f(this.uniform("uBodyAlpha"), frame.body.alpha);
    gl.uniform4f(this.uniform("uBody"), frame.body.sx, frame.body.sy, frame.body.spin, 0);
    gl.uniform4f(this.uniform("uBody2"), frame.body.dx, frame.body.dy, 0, 0);
    gl.uniform1i(this.uniform("uMode"), frame.eyesOnly ? 1 : 0);
    gl.uniform1f(this.uniform("uEyeAlpha"), frame.eyeAlpha);

    gl.uniform1f(this.uniform("uBase"), frame.body.base);
    const terms = scratch("term", MAX_TERMS * 4);
    terms.fill(0);
    for (let i = 0; i < Math.min(frame.body.terms.length, MAX_TERMS); i++) {
      const t = frame.body.terms[i]!;
      terms[i * 4] = t.amp;
      terms[i * 4 + 1] = t.freq;
      terms[i * 4 + 2] = t.phase;
    }
    gl.uniform1i(this.uniform("uTermCount"), Math.min(frame.body.terms.length, MAX_TERMS));
    gl.uniform4fv(this.uniform("uTerm"), terms);

    const drips = scratch("drip", MAX_DRIPS * 4);
    drips.fill(0);
    for (let i = 0; i < Math.min(frame.body.drips.length, MAX_DRIPS); i++) {
      const d = frame.body.drips[i]!;
      drips[i * 4] = d.x;
      drips[i * 4 + 1] = d.y;
      drips[i * 4 + 2] = d.r;
    }
    gl.uniform1i(this.uniform("uDripCount"), Math.min(frame.body.drips.length, MAX_DRIPS));
    gl.uniform4fv(this.uniform("uDrip"), drips);

    const count = Math.min(frame.frags.length, MAX_FRAGS);
    const frag = scratch("frag", MAX_FRAGS * 4);
    const fragXf = scratch("fragXf", MAX_FRAGS * 4);
    frag.fill(0);
    fragXf.fill(0);
    for (let i = 0; i < count; i++) {
      const f = frame.frags[i]!;
      frag[i * 4] = f.x;
      frag[i * 4 + 1] = f.y;
      frag[i * 4 + 2] = f.r;
      frag[i * 4 + 3] = f.alpha;
      fragXf[i * 4] = f.ax;
      fragXf[i * 4 + 1] = f.ay;
      fragXf[i * 4 + 2] = f.rot;
    }
    gl.uniform1i(this.uniform("uFragCount"), count);
    gl.uniform4fv(this.uniform("uFrag"), frag);
    gl.uniform4fv(this.uniform("uFragXf"), fragXf);

    const eyes = Math.min(frame.eyes.length, MAX_EYES);
    const eye = scratch("eye", MAX_EYES * 4);
    const eyeAx = scratch("eyeAx", MAX_EYES * 4);
    const eyeK = scratch("eyeK", 2);
    eye.fill(0);
    eyeAx.fill(0);
    eyeK.fill(1);
    for (let i = 0; i < eyes; i++) {
      const e = frame.eyes[i]!;
      eye[i * 4] = e.cx;
      eye[i * 4 + 1] = e.cy;
      eye[i * 4 + 2] = e.hw;
      eye[i * 4 + 3] = e.hh;
      eyeAx[i * 4] = e.ax;
      eyeAx[i * 4 + 1] = e.ay;
      eyeAx[i * 4 + 2] = e.bx;
      eyeAx[i * 4 + 3] = e.by;
      eyeK[i] = e.k;
    }
    gl.uniform1i(this.uniform("uEyeCount"), eyes);
    gl.uniform4fv(this.uniform("uEye"), eye);
    gl.uniform4fv(this.uniform("uEyeAx"), eyeAx);
    gl.uniform2fv(this.uniform("uEyeK"), eyeK);

    const n = frame.notif;
    gl.uniform4f(this.uniform("uNotif"), n?.x ?? 0, n?.y ?? 0, n?.r ?? 0, n?.notch ?? 0);

    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  dispose() {
    const gl = this.gl;
    gl.deleteProgram(this.program);
    const lose = gl.getExtension("WEBGL_lose_context");
    lose?.loseContext();
  }
}
