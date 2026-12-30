// The solid models of the space map, drawn on the graphics card (WebGL 2): wrecks as real shapes with plating, soot
// and the shadows of the star's light (built by scripts/models.py), and stations as holograms (hologram.js). Our own shapes.
// Without WebGL the map keeps the simple drawings (solids.js).
import { dice } from "./artwork.js";
import { starColours } from "./systems.js";
import { holograms, isHologram } from "./hologram.js";

const FILES = { wreck: ["wreck1"] }, SHADOW = 2048;
const VERT = `#version 300 es
layout(location=0) in vec3 p; layout(location=1) in vec2 ms; layout(location=2) in vec2 uv; layout(location=3) in vec3 n; layout(location=4) in float l;
uniform mat3 view, turn; uniform mat4 sunM; out vec3 N, P, S; out vec2 U; out float L, soot; flat out int mat;
void main() { vec3 w = p * 1.0922667; N = n; P = w; U = uv * 327.67; L = l; soot = ms.y / 255.; mat = int(ms.x + .5); S = (sunM * vec4(w + n * .0016, 1.)).xyz * .5 + .5; vec3 v = view * w; gl_Position = vec4(v.xy * .98, -v.z * .5, 1.); }`;
const FRAG = `#version 300 es
precision highp float; precision highp sampler2DShadow;
in vec3 N, P, S; in vec2 U; in float L, soot; flat in int mat; out vec4 o;
uniform sampler2DShadow shadow; uniform vec3 sun, eye, light, sky, paint; uniform float seed;
float h1(vec2 p) { p = fract(p * vec2(.1031, .1030) + seed * .013); p += dot(p, p.yx + 33.33); return fract((p.x + p.y) * p.x * 7.13 + p.y * 3.7); }
float h3(vec3 p) { p = fract(p * .1031 + .07); p += dot(p, p.zyx + 31.32); return fract((p.x + p.y) * p.z); }
float n3(vec3 p) { vec3 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f); return mix(mix(mix(h3(i), h3(i + vec3(1, 0, 0)), f.x), mix(h3(i + vec3(0, 1, 0)), h3(i + vec3(1, 1, 0)), f.x), f.y), mix(mix(h3(i + vec3(0, 0, 1)), h3(i + vec3(1, 0, 1)), f.x), mix(h3(i + vec3(0, 1, 1)), h3(i + vec3(1, 1, 1)), f.x), f.y), f.z); }
float fbm(vec3 p) { return n3(p) * .5 + n3(p * 2.1) * .28 + n3(p * 4.3) * .15 + n3(p * 9.1) * .07; }
/** Plates of size s: x a groove between them (0 to 1), y a number of its own for each. */
vec2 plates(vec2 u, vec2 s, float w) {
  vec2 q = u / s; q.x += .5 * mod(floor(q.y), 2.) + h1(vec2(floor(q.y), 3.)) * .6; vec2 i = floor(q), f = fract(q), e = min(f, 1. - f) * s, a = fwidth(u) * .75 + 1e-4;
  // Too small to see: only their mean stays.
  float far = clamp(1.4 - max(a.x, a.y) / (min(s.x, s.y) * .35), 0., 1.), line = 1. - min(smoothstep(w, w + a.x * 1.4, e.x), smoothstep(w, w + a.y * 1.4, e.y));
  return vec2(line * far, mix(.5, h1(i), far));
}
float lit() { float s = 0.; for (int x = -1; x <= 1; x++) for (int y = -1; y <= 1; y++) s += texture(shadow, vec3(S.xy + vec2(x, y) / ${SHADOW}. * 1.1, S.z - .0012)); return s / 9.; }
void main() {
  vec3 n = normalize(N), v = eye; if (dot(n, v) < 0.) n = -n;
  float dirt = fbm(P * 9.), fine = fbm(P * 46.), rough = .5, metal = .55; vec3 col, glow = vec3(0.); vec2 big = plates(U, vec2(4.6, 3.1), .035), small = plates(U + 17., vec2(1.45, 1.05), .02);
  float groove = max(big.x, small.x * .7 * step(.35, big.y));
  if (mat == 0) { col = mix(vec3(.40, .42, .44), vec3(.56, .565, .56), big.y) * (.86 + .2 * small.y); if (big.y > .9) col *= .55; if (small.y > .94) col = mix(col, paint, .65); rough = .42 + .25 * small.y; }
  else if (mat == 1) { col = mix(vec3(.10, .108, .12), vec3(.20, .21, .225), small.y) * (.8 + .4 * big.y); rough = .55; metal = .7; }
  else if (mat == 2) { col = paint * (.75 + .4 * big.y); if (small.y > .8) col = vec3(.35); rough = .5; metal = .2; }
  else { col = mix(vec3(.12, .105, .095), vec3(.27, .19, .13), smoothstep(.4, .75, dirt)) * (.7 + .5 * fine); rough = .75; metal = .6; }
  // Dust and streaks, bright scratched edges in the open, soot around what burnt.
  bool plain = mat != 3 && mat != 5 && mat < 6;
  if (plain) {
    col *= mix(1., .58, groove); col = mix(col, vec3(.21, .17, .13), smoothstep(.5, .78, dirt) * .4); col *= .82 + .34 * fine;
    float burnt = smoothstep(.22, .85, soot + (dirt - .5) * .75 + (fine - .5) * .3); vec3 ash = mix(vec3(.035, .032, .03), vec3(.21, .115, .06), smoothstep(.45, .7, fbm(P * 21. + 3.)) * .75);
    col = mix(col, ash, burnt * .93); rough = mix(rough, .92, burnt); metal *= 1. - .6 * burnt; rough += (fine - .5) * .3;
    // Small dents bend the light.
    float e = .0035, b = fbm(P * 30.); vec3 bump = vec3(fbm((P + vec3(e, 0, 0)) * 30.), fbm((P + vec3(0, e, 0)) * 30.), fbm((P + vec3(0, 0, e)) * 30.)) - b; n = normalize(n - (bump - n * dot(bump, n)) * (.5 + 1.8 * burnt));
  }
  rough = clamp(rough, .12, 1.);
  float ao = pow(L, 1.35), nl = max(dot(n, sun), 0.), nv = max(dot(n, v), .05); vec3 h = normalize(sun + v), f0 = mix(vec3(.04), col, metal); float nh = max(dot(n, h), 0.), a = rough * rough, d = nh * nh * (a * a - 1.) + 1., D = a * a / (3.1416 * d * d), k = a * .5 + .1, G = 1. / ((nl * (1. - k) + k) * (nv * (1. - k) + k) * 4.);
  vec3 F = f0 + (1. - f0) * pow(1. - max(dot(h, v), 0.), 5.), body = col * (1. - metal * .75); float s = nl > 0. ? lit() : 0.;
  vec3 c = (body / 3.1416 + min(D * G, mat == 6 ? .35 : 9.) * F) * light * nl * s * mix(.55, 1., ao);
  // What comes from the gas around: from everywhere, a bit more from above; and a thin light along the far edge.
  c += (body + F * .5) * sky * ao * (.72 + .4 * n.z); c += sky * pow(1. - nv, 4.) * ao * .55;
  c += glow; c = c * (2.51 * c + .03) / (c * (2.43 * c + .59) + .14);
  o = vec4(pow(clamp(c, 0., 1.), vec3(1. / 2.2)), 1.);
}`;
const SVERT = `#version 300 es
layout(location=0) in vec3 p; uniform mat4 sunM; void main() { gl_Position = sunM * vec4(p * 1.0922667, 1.); }`;
const SFRAG = `#version 300 es
precision mediump float; void main() {}`;

let gl = null, canvas = null, main = null, dark = null, holo = null, broken = false;
const models = new Map(), waiting = new Set();

function program(v, f) {
  const p = gl.createProgram();
  for (const [t, s] of [[gl.VERTEX_SHADER, v], [gl.FRAGMENT_SHADER, f]]) { const o = gl.createShader(t); gl.shaderSource(o, s); gl.compileShader(o); if (!gl.getShaderParameter(o, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(o)); gl.attachShader(p, o); }
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
  const at = {};
  for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) { const n = gl.getActiveUniform(p, i).name; at[n] = gl.getUniformLocation(p, n); }
  return { p, at };
}
function start() {
  if (gl || broken) return !!gl;
  try {
    canvas = document.createElement("canvas");
    canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); gl = null; models.clear(); broken = true; });
    gl = canvas.getContext("webgl2", { alpha: true, antialias: true, powerPreference: "low-power", preserveDrawingBuffer: false });
    if (!gl) throw new Error("no WebGL 2");
    main = program(VERT, FRAG); dark = program(SVERT, SFRAG); holo = holograms(gl, program);
    gl.enable(gl.DEPTH_TEST);
  } catch (e) { console.warn("Models are drawn simply:", e.message); broken = true; gl = null; }
  return !!gl;
}
/** Loads a model; `then` runs once it is there. */
async function load(file, then) {
  if (waiting.has(file)) return;
  waiting.add(file);
  const b = await fetch(`/trip/models/${file}.bin`).then((r) => (r.ok ? r.arrayBuffer() : null)).catch(() => null);
  if (!b || !gl) { models.set(file, null); return; }
  const [nv, ni] = new Uint32Array(b, 4, 2), vao = gl.createVertexArray();
  gl.bindVertexArray(vao);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(b, 12, nv * 16), gl.STATIC_DRAW);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint8Array(b, 12 + nv * 16, ni * 2), gl.STATIC_DRAW);
  [[3, gl.SHORT, true, 0], [2, gl.UNSIGNED_BYTE, false, 6], [2, gl.SHORT, true, 8], [3, gl.BYTE, true, 12], [1, gl.UNSIGNED_BYTE, true, 15]].forEach(([n, t, norm, off], i) => { gl.enableVertexAttribArray(i); gl.vertexAttribPointer(i, n, t, norm, 16, off); });
  gl.bindVertexArray(null);
  const map = gl.createTexture(), fb = gl.createFramebuffer();
  gl.bindTexture(gl.TEXTURE_2D, map); gl.texStorage2D(gl.TEXTURE_2D, 1, gl.DEPTH_COMPONENT24, SHADOW, SHADOW);
  for (const [k, v] of [[gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE], [gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL], [gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
  gl.bindFramebuffer(gl.FRAMEBUFFER, fb); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, map, 0); gl.drawBuffers([gl.NONE]); gl.readBuffer(gl.NONE); gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  models.set(file, { vao, ni, map, fb, sun: "" });
  then?.();
}

const unit = (v) => { const l = Math.hypot(...v) || 1; return v.map((x) => x / l); }, cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const rgb = (hex, by = 1) => [1, 3, 5].map((i) => (parseInt(hex.slice(i, i + 2), 16) / 255) ** 2.2 * by);
const PAINTS = [[0.42, 0.15, 0.05], [0.09, 0.2, 0.32], [0.45, 0.33, 0.07], [0.3, 0.32, 0.34], [0.1, 0.26, 0.22]];
/** Which model a place gets, and how it stands and is painted: always the same for the same name. */
const looks = new Map();
function lookOf(kind, name) {
  const k = `${kind} ${name}`;
  if (!looks.has(k)) { const r = dice(k), files = FILES[kind]; looks.set(k, { file: files?.[Math.floor(r() * files.length)], spin: r() * 6.283, lean: kind === "wreck" ? (r() - 0.5) * 0.9 : 0, paint: PAINTS[Math.floor(r() * PAINTS.length)], seed: Math.floor(r() * 90) }); }
  return looks.get(k);
}

/** Whether a place of this kind has a model that can be drawn now; `then` runs once a missing one is loaded. */
export function hasModel(kind, name, then) {
  if (!(FILES[kind] || isHologram(kind)) || !start()) return false;
  if (isHologram(kind)) return true;
  const { file } = lookOf(kind, name);
  if (!models.has(file)) { load(file, then); return false; }
  return !!models.get(file);
}

const last = new Map(); // drawn for the same view already: { key, img }
/** Paints it on the 2D canvas `c`, reaching about `r` pixels around x, y. `sun`: the way to the star; `d`: canvas pixels per
 *  map pixel; `system`: its star's colour and the gas around light it; `t`: seconds, for the light that wanders over a hologram. */
export function paintModel(c, { id, kind, name, x, y, r, alpha = 1 }, cam, sun, d, system, tint, t = 0) {
  const look = lookOf(kind, name), glows = isHologram(kind), m = models.get(look.file), size = Math.min(2048, Math.ceil((r * 2 * d) / 16) * 16), key = [kind, name, size, cam.bear, cam.tip, glows ? t : sun, system].join();
  if (!(m || glows) || !gl) return;
  let was = last.get(id);
  if (was?.key !== key) {
    // The model's own directions: spun and leaned as its name says.
    const cs = Math.cos(look.spin), sn = Math.sin(look.spin), cl = Math.cos(look.lean), sl = Math.sin(look.lean);
    const out = (v) => { const [a, b, z] = [v[0], v[1] * cl - v[2] * sl, v[1] * sl + v[2] * cl]; return [a * cs - b * sn, a * sn + b * cs, z]; }, axes = [[1, 0, 0], [0, 1, 0], [0, 0, 1]].map(out);
    const cols = axes.map((a) => { const q = cam.to(...a); return [q.x, q.y, q.d]; }), into = (v) => axes.map((a) => a[0] * v[0] + a[1] * v[1] + a[2] * v[2]);
    const clear = () => { if (canvas.width !== size) canvas.width = canvas.height = size; gl.viewport(0, 0, size, size); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT); };
    if (glows) { clear(); holo(kind, { view: cols.flat(), size, d, t, system }); } else {
      const s = unit(into(sun)), eye = [cols[0][2], cols[1][2], cols[2][2]];
      const u = unit(cross(Math.abs(s[2]) < 0.9 ? [0, 0, 1] : [1, 0, 0], s)), w = cross(s, u), M = new Float32Array([u[0], w[0], -s[0], 0, u[1], w[1], -s[1], 0, u[2], w[2], -s[2], 0, 0, 0, 0, 1]);
      gl.bindVertexArray(m.vao);
      if (m.sun !== s.join()) {
        m.sun = s.join();
        gl.bindFramebuffer(gl.FRAMEBUFFER, m.fb); gl.viewport(0, 0, SHADOW, SHADOW); gl.clear(gl.DEPTH_BUFFER_BIT); gl.useProgram(dark.p); gl.uniformMatrix4fv(dark.at.sunM, false, M);
        gl.enable(gl.POLYGON_OFFSET_FILL); gl.polygonOffset(1.5, 3); gl.drawElements(gl.TRIANGLES, m.ni, gl.UNSIGNED_SHORT, 0); gl.disable(gl.POLYGON_OFFSET_FILL); gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      }
      clear(); gl.useProgram(main.p); gl.bindTexture(gl.TEXTURE_2D, m.map);
      const a = main.at, [, , mid, hi] = starColours(system).map((h) => rgb(h));
      gl.uniformMatrix3fv(a.view, false, cols.flat()); gl.uniformMatrix4fv(a.sunM, false, M); gl.uniform3fv(a.sun, s); gl.uniform3fv(a.eye, eye);
      gl.uniform3fv(a.light, mid.map((v, i) => 4.9 * (0.35 * v + 0.65 * hi[i]))); gl.uniform3fv(a.sky, rgb(tint, 0.22).map((v) => v + 0.05)); gl.uniform3fv(a.paint, look.paint); gl.uniform1f(a.seed, look.seed);
      gl.drawElements(gl.TRIANGLES, m.ni, gl.UNSIGNED_SHORT, 0); gl.bindVertexArray(null);
    }
    const img = was?.img ?? document.createElement("canvas");
    img.width = img.height = size; img.getContext("2d").drawImage(canvas, 0, 0);
    if (last.size > 8 && !was) last.delete(last.keys().next().value);
    was = { key, img }; last.set(id, was);
  }
  c.globalAlpha = alpha; c.imageSmoothingQuality = "high"; c.drawImage(was.img, x - r, y - r, r * 2, r * 2); c.globalAlpha = 1;
}
