// One fragment shader for the whole mascot: an analytic four-harmonic outline
// per pixel, drips smooth-unioned into it, shards and eye cuts in the same pass.
export const MAX_TERMS = 4;
export const MAX_DRIPS = 8;
export const MAX_FRAGS = 20;
export const MAX_EYES = 2;

const NECK = 0.17;

export const VERTEX = `#version 300 es
void main() {
  vec2 p = vec2((gl_VertexID == 1) ? 3.0 : -1.0, (gl_VertexID == 2) ? 3.0 : -1.0);
  gl_Position = vec4(p, 0.0, 1.0);
}`;

export const FRAGMENT = `#version 300 es
precision highp float;
out vec4 outColor;

uniform vec2 uSize;
uniform vec4 uView;      // cx, cy, halfW, halfH
uniform vec3 uInk;
uniform vec3 uNotifColor;
uniform float uBodyAlpha;
uniform vec4 uBody;      // sx, sy, spin, -
uniform vec4 uBody2;     // dx, dy, -, -
uniform float uBase;
uniform int uTermCount;
uniform vec4 uTerm[${MAX_TERMS}];   // amp, freq, phase, -
uniform int uDripCount;
uniform vec4 uDrip[${MAX_DRIPS}];   // x, y, r, -
uniform int uFragCount;
uniform vec4 uFrag[${MAX_FRAGS}];   // x, y, r, alpha
uniform vec4 uFragXf[${MAX_FRAGS}]; // ax, ay, rot, -
uniform int uEyeCount;
uniform vec4 uEye[${MAX_EYES}];     // cx, cy, hw, hh
uniform vec4 uEyeAx[${MAX_EYES}];   // ax, ay, bx, by
uniform vec2 uEyeK;
uniform float uEyeAlpha;
uniform vec4 uNotif;     // x, y, r, notch; r <= 0 means none
uniform int uMode;       // 0 = body, 1 = eyes only

float roundedBox(vec2 d, vec2 half_, float r) {
  vec2 q = abs(d) - (half_ - r);
  return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

float smin(float a, float b, float k) {
  float h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
  return mix(b, a, h) - k * h * (1.0 - h);
}

// The eye's frame is the sphere's projected tangent basis, which is orthogonal
// but not unit: a far eye must foreshorten. Divide by the squared axis lengths,
// or a projection masquerades as an inverse and the far eye grows instead.
float eyeSdf(int i, vec2 p) {
  vec2 d = p - uEye[i].xy;
  d.y /= max(uEyeK[i], 0.05);
  vec2 ax = uEyeAx[i].xy;
  vec2 bx = uEyeAx[i].zw;
  float la2 = max(dot(ax, ax), 1e-4);
  float lb2 = max(dot(bx, bx), 1e-4);
  vec2 q = vec2(dot(d, ax) / la2, dot(d, bx) / lb2);
  float sd = roundedBox(q, uEye[i].zw, min(uEye[i].z, uEye[i].w));
  return sd * min(sqrt(la2), sqrt(lb2));
}

void main() {
  vec2 uv = vec2(gl_FragCoord.x / uSize.x, 1.0 - gl_FragCoord.y / uSize.y);
  vec2 p = uView.xy + (uv * 2.0 - 1.0) * uView.zw;
  float px = 2.0 * uView.z / uSize.x;

  if (uMode == 1) {
    float ink = 0.0;
    for (int i = 0; i < ${MAX_EYES}; i++) {
      if (i >= uEyeCount) break;
      ink = max(ink, 1.0 - smoothstep(-1.5 * px, 1.5 * px, eyeSdf(i, p)));
    }
    ink *= uEyeAlpha;
    outColor = vec4(uInk * ink, ink);
    return;
  }

  vec2 q0 = p - uBody2.xy;
  float c = cos(uBody.z);
  float s = sin(uBody.z);
  vec2 q = vec2(q0.x * c + q0.y * s, -q0.x * s + q0.y * c) / uBody.xy;
  float th = atan(q.y, q.x);
  float rr = uBase;
  for (int i = 0; i < ${MAX_TERMS}; i++) {
    if (i >= uTermCount) break;
    rr += uTerm[i].x * cos(uTerm[i].y * th + uTerm[i].z);
  }
  float sd = length(q) - rr;
  for (int i = 0; i < ${MAX_DRIPS}; i++) {
    if (i >= uDripCount) break;
    sd = smin(sd, length(q - uDrip[i].xy) - uDrip[i].z, ${NECK.toFixed(2)});
  }
  float body = 1.0 - smoothstep(-1.5 * px, 1.5 * px, sd);

  // Shards of a burst: elliptical blobs, composited with the body.
  for (int i = 0; i < ${MAX_FRAGS}; i++) {
    if (i >= uFragCount) break;
    vec2 d = p - uFrag[i].xy;
    float cr = cos(uFragXf[i].z);
    float sr = sin(uFragXf[i].z);
    d = vec2(d.x * cr + d.y * sr, -d.x * sr + d.y * cr) / (vec2(uFragXf[i].x, uFragXf[i].y) * uFrag[i].z);
    float fsd = (length(d) - 1.0) * uFrag[i].z * min(uFragXf[i].x, uFragXf[i].y);
    body = max(body, (1.0 - smoothstep(-1.5 * px, 1.5 * px, fsd)) * uFrag[i].w);
  }

  // Holes: eyes and the notification's notch.
  for (int i = 0; i < ${MAX_EYES}; i++) {
    if (i >= uEyeCount) break;
    body *= 1.0 - (1.0 - smoothstep(-1.5 * px, 1.5 * px, eyeSdf(i, p))) * uEyeAlpha;
  }
  float dotMask = 0.0;
  if (uNotif.z > 0.0) {
    float dist = length(p - uNotif.xy);
    body *= 1.0 - (1.0 - smoothstep(uNotif.w - 1.5 * px, uNotif.w + 1.5 * px, dist));
    dotMask = 1.0 - smoothstep(uNotif.z - 1.5 * px, uNotif.z + 1.5 * px, dist);
  }

  float alpha = max(body * uBodyAlpha, dotMask);
  vec3 color = mix(uInk, uNotifColor, dotMask / max(alpha, 1e-4));
  outColor = vec4(color * alpha, alpha);
}`;
