// Stations on the space map as holograms: simple shapes, see-through, that glow at their edges and rims, with fine
// lines across and a band of light that wanders up. Our own shapes. Drawn in the WebGL picture of models.js.

const TAU = Math.PI * 2, unit = (v) => { const l = Math.hypot(...v) || 1; return v.map((x) => x / l); }, sub = (a, b) => a.map((v, i) => v - b[i]), cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const seeded = (s) => () => (s = (s * 16807) % 2147483647) / 2147483647;

/** Collects faces (corners seen from outside, against the clock); `kind`: 0 hull, 1 rock, 2 a lit part. */
function shape() {
  const tris = []; let at = (p) => p;
  const face = (p, kind = 0) => { const q = p.map((v) => at(v)); for (let i = 1; i + 1 < q.length; i++) tris.push({ p: [q[0], q[i], q[i + 1]], kind }); };
  return {
    tris, face,
    put(f, make) { const was = at; at = (p) => was(f(p)); make(); at = was; },
    /** Turned around the third axis; `prof`: [radius, height] from below, `n` sides, `from`: where the first corner is. */
    lathe(prof, n, kind = 0, from = 0) {
      const ring = ([r, z]) => Array.from({ length: n }, (_, i) => { const a = from + (i / n) * TAU; return [Math.cos(a) * r, Math.sin(a) * r, z]; });
      for (let k = 1; k < prof.length; k++) { const a = ring(prof[k - 1]), b = ring(prof[k]); for (let i = 0; i < n; i++) { const j = (i + 1) % n; if (prof[k - 1][0] < 1e-6) face([a[0], b[j], b[i]], kind); else if (prof[k][0] < 1e-6) face([a[i], a[j], b[0]], kind); else face([a[i], a[j], b[j], b[i]], kind); } }
      if (prof[0][0] > 1e-6) face(ring(prof[0]).reverse(), kind);
      if (prof.at(-1)[0] > 1e-6) face(ring(prof.at(-1)), kind);
    },
    box(x, y, z, w, d, h, kind = 0) { this.put(([a, b, c]) => [x + a * w, y + b * d, z + c * h], () => { const s = 0.5, v = [[-s, -s, -s], [s, -s, -s], [s, s, -s], [-s, s, -s], [-s, -s, s], [s, -s, s], [s, s, s], [-s, s, s]]; for (const f of [[3, 2, 1, 0], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]]) face(f.map((i) => v[i]), kind); }); },
  };
}
const turned = (a) => { const c = Math.cos(a), s = Math.sin(a); return ([x, y, z]) => [x * c - y * s, x * s + y * c, z]; };
const moved = (x, y, z) => (p) => [p[0] + x, p[1] + y, p[2] + z];

function pad(s, x, r = 7.5) { s.put(moved(x, 0, 0), () => { s.lathe([[r, -0.7], [r, 0.7]], 8, 0, TAU / 16); s.lathe([[r * 0.55, 0.75], [r * 0.55, 0.95]], 8, 2, TAU / 16); }); }

const SHAPES = {
  /** A ring of long modules around a tower, four spokes, four landing pads. */
  station() {
    const s = shape();
    s.lathe([[1.5, -44], [4.5, -38], [4.5, -30], [9, -25], [9, -12], [14, -7], [14, 7], [9.5, 12], [9.5, 24], [6, 28], [6, 34], [1.6, 37]], 16);
    s.lathe([[14.15, -1.6], [14.15, 1.6]], 16, 2); s.lathe([[9.65, 16.5], [9.65, 18.5]], 16, 2); s.lathe([[0.45, 37], [0.1, 58]], 3);
    const N = 24, prof = [[54, -4], [62, -4], [64, -1.6], [64, 1.6], [62, 4], [54, 4]];
    for (let i = 0; i < N; i++) {
      const wide = i % 3 !== 0, half = (TAU / N) * (wide ? 0.47 : 0.5) , q = prof.map(([r, z]) => (wide ? [r, z] : [58 + (r - 58) * 0.62, z * 0.62])), ends = [-half, half].map((a) => q.map(([r, z]) => [Math.cos(a) * r, Math.sin(a) * r, z]));
      s.put(turned(((i + 0.5) / N) * TAU), () => { for (let k = 0; k < 6; k++) { const m = (k + 1) % 6; s.face([ends[0][k], ends[0][m], ends[1][m], ends[1][k]].reverse()); } s.face(ends[0]); s.face([...ends[1]].reverse()); if (wide) { const r = 64.12; s.face([[Math.cos(-half * 0.7) * r, Math.sin(-half * 0.7) * r, -0.8], [Math.cos(half * 0.7) * r, Math.sin(half * 0.7) * r, -0.8], [Math.cos(half * 0.7) * r, Math.sin(half * 0.7) * r, 0.8], [Math.cos(-half * 0.7) * r, Math.sin(-half * 0.7) * r, 0.8]], 2); } });
    }
    for (let i = 0; i < 4; i++) s.put(turned((i / 4) * TAU), () => { s.box(34, 0, 0, 41, 3.4, 3.4); s.box(34, 0, 0, 3, 6, 6); });
    for (let i = 0; i < 4; i++) s.put(turned(((i + 0.5) / 4) * TAU), () => { s.box(73, 0, 0, 20, 2.4, 2.4); pad(s, 89); });
    return s.tris;
  },
  /** A rock with a dock cut into its side, a tower on top, a collar around it and pads on arms. */
  rockstation() {
    const s = shape(), rnd = seeded(77), g = (1 + Math.sqrt(5)) / 2;
    const V = [[-1, g, 0], [1, g, 0], [-1, -g, 0], [1, -g, 0], [0, -1, g], [0, 1, g], [0, -1, -g], [0, 1, -g], [g, 0, -1], [g, 0, 1], [-g, 0, -1], [-g, 0, 1]].map(unit);
    let F = [[0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8], [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1]];
    for (let k = 0; k < 2; k++) { const mids = new Map(), mid = (a, b) => { const key = a < b ? `${a},${b}` : `${b},${a}`; if (!mids.has(key)) { mids.set(key, V.length); V.push(unit(V[a].map((x, i) => x + V[b][i]))); } return mids.get(key); }; F = F.flatMap(([a, b, c]) => { const x = mid(a, b), y = mid(b, c), z = mid(c, a); return [[a, x, z], [x, b, y], [z, y, c], [x, y, z]]; }); }
    // Lumps, flats where something big broke off, and a few craters.
    const lumps = Array.from({ length: 9 }, () => [unit([rnd() - 0.5, rnd() - 0.5, rnd() - 0.5]), 0.1 + rnd() * 0.2]), cuts = Array.from({ length: 9 }, () => [unit([rnd() - 0.5, rnd() - 0.5, (rnd() - 0.5) * 0.8]), 0.8 + rnd() * 0.16]), pits = Array.from({ length: 10 }, () => [unit([rnd() - 0.5, rnd() - 0.5, rnd() - 0.5]), 0.13 + rnd() * 0.15]);
    const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2], dock = unit([1, -0.12, 0.05]);
    const P = V.map((v) => {
      let r = 0.92; for (const [d, h] of lumps) r += h * Math.max(0, dot(v, d)) ** 5; for (const [d, h] of cuts) { const c = dot(v, d); if (c > 0.1) r = Math.min(r, h / c); }
      for (const [d, w] of pits) { const a = Math.acos(Math.min(1, dot(v, d))) / w; if (a < 1.25) r -= a < 1 ? w * 0.32 * (1 - a * a) - 0.012 : -0.012 * (1.25 - a) * 4; }
      const c = dot(v, dock); if (c > 0.55) r = Math.min(r, 0.68 / c); if (v[2] > 0.82) r = Math.min(r, 0.7 / v[2]);
      r += (rnd() - 0.5) * 0.07; return [v[0] * r * 62, v[1] * r * 52, v[2] * r * 47];
    });
    for (const f of F) s.face(f.map((i) => P[i]), 1);
    // The dock: a frame around an opening with light inside.
    s.put(([x, y, z]) => turned(Math.atan2(dock[1], dock[0]))([x, y, z]), () => {
      s.box(45, 0, 15, 11, 42, 4); s.box(45, 0, -11, 11, 42, 4); for (const q of [-1, 1]) { s.box(45, q * 19, 2, 11, 4, 22); s.box(55, q * 16, -11, 16, 2.4, 1.6); }
      s.face([[44.6, -17, -9], [44.6, 17, -9], [44.6, 17, 13], [44.6, -17, 13]], 2); for (const q of [-8, 0, 8]) s.box(45, q, 2, 1.2, 0.8, 21);
      s.box(60, 0, -11.4, 26, 25, 1.4);
      s.put(moved(62, 0, -10.4), () => s.lathe([[6.4, 0], [6.4, 0.3]], 8, 2, TAU / 16));
    });
    // The tower on top and the mast.
    s.put(moved(-4, 2, 30), () => { s.lathe([[18, -8], [18, 3], [13, 6]], 12); s.lathe([[9, 6], [9, 17], [6, 20], [6, 27], [2, 30]], 12); s.lathe([[9.15, 10], [9.15, 12.4]], 12, 2); s.lathe([[6.15, 22.4], [6.15, 24.2]], 12, 2); s.lathe([[0.45, 30], [0.1, 47]], 3); for (let i = 0; i < 3; i++) s.put(turned(0.6 + (i / 3) * TAU), () => { s.box(20, 0, 9, 24, 2.2, 2.2); s.put(moved(0, 0, 9), () => pad(s, 37, 6.4)); }); });
    // Outposts and a pipe along the rock.
    s.put(moved(-6, 0, -33), () => { s.lathe([[1.4, -22], [6, -17], [6, -9], [11, -5], [11, 8]], 12); s.lathe([[6.15, -14], [6.15, -12]], 12, 2); });
    for (const [a, z] of [[2.3, 4], [3.6, -6], [4.5, 9]]) s.put(turned(a), () => { s.box(47, 0, z, 16, 13, 9); s.box(55.2, 0, z + 1, 0.4, 9, 2.4, 2); s.box(50, 0, z + 6.4, 7, 6, 4); });
    return s.tris;
  },
};

/** Seconds the band of light takes from below to above. */
export const LAP = 9;

const FILL = [`attribute vec3 p, n; attribute float k; uniform mat3 view; uniform vec2 scale; varying vec3 N, P, G; varying float K; void main() { G = n; vec3 q = view * p; N = view * n; P = p; K = k; gl_Position = vec4(q.xy * scale, -q.z * .4, 1.); }`,
  `precision highp float; varying vec3 N, P, G; varying float K; uniform vec3 mid, hi, lo; uniform float t, px; void main() {
    float f = abs(normalize(N).z), rim = pow(1. - f, 2.2), line = .5 + .5 * sin(gl_FragCoord.y / px * 2.1), sweep = exp(-pow((P.z - (fract(t / ${LAP}.) * 1.7 - .85)) * 9., 2.));
    vec3 c = mix(lo * .5, mid * .34, clamp(P.z * .5 + .5, 0., 1.)) * (.5 + .5 * f) * (.55 + .95 * max(0., dot(normalize(G), vec3(-.45, -.5, .74)))) * 1.25 + mid * rim * .42; float a = .34 + .3 * rim;
    if (K > 1.5) { c = mix(mid, hi, .55) * .85; a = .8; }
    c += mid * sweep * .3; c *= .8 + .2 * line; gl_FragColor = vec4(c, a); }`];
// Every line is a strip as wide as it should look: `side` pushes its corners apart on the screen.
const LINE = [`attribute vec3 p, o; attribute vec2 side; attribute float k; uniform mat3 view; uniform vec2 scale, size; uniform float w; varying float K, S, Z; varying vec3 P; void main() { vec3 a = view * p, b = view * o; vec2 d = (b.xy - a.xy) * scale * size; d = length(d) > 1e-5 ? normalize(d) : vec2(1, 0); K = k; S = side.x; P = p; Z = a.z; gl_Position = vec4(a.xy * scale + vec2(-d.y, d.x) * side.x * side.y * w / size * 2., -a.z * .4 - .0016, 1.); }`,
  `precision highp float; varying float K, S, Z; varying vec3 P; uniform vec3 mid, hi; uniform float o, t; void main() { float s = 1. - abs(S), glow = s * s * .3 + smoothstep(.62, .9, s), sweep = exp(-pow((P.z - (fract(t / ${LAP}.) * 1.7 - .85)) * 9., 2.)); vec3 c = mix(mid, hi, .18 + .5 * smoothstep(.75, 1., s) + sweep * .5); gl_FragColor = vec4(c, 1.) * glow * o * (K > 1.3 && K < 1.5 ? .2 : K > .5 && K < 1.5 ? .5 : 1.) * (.62 + .38 * clamp(Z + .5, 0., 1.) + sweep * .6); }`];


const LIGHT = { blue: ["#58d0ff", "#dff7ff", "#0b3a66"], fire: ["#ff9a45", "#fff0d8", "#6a2406"] };
const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);

/** Whether a place of this kind is drawn as a hologram. */
export const isHologram = (kind) => kind in SHAPES;

/** The holograms of one WebGL 2 picture; `program` builds its programs (models.js). */
export function holograms(gl, program) {
  const fill = program(...FILL), line = program(...LINE), made = new Map();
  const upload = (p, data, parts) => {
    const vao = gl.createVertexArray(), total = parts.reduce((n, x) => n + x[1], 0);
    gl.bindVertexArray(vao); gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.STATIC_DRAW);
    let off = 0;
    for (const [name, n] of parts) { const a = gl.getAttribLocation(p.p, name); if (a >= 0) { gl.enableVertexAttribArray(a); gl.vertexAttribPointer(a, n, gl.FLOAT, false, total * 4, off * 4); } off += n; }
    gl.bindVertexArray(null);
    return { vao, n: data.length / total };
  };
  function make(kind) {
    const tris = SHAPES[kind](), size = Math.max(...tris.flatMap((t) => t.p.map((v) => Math.hypot(...v)))), key = (v) => v.map((x) => Math.round(x * 20)).join(), f = [], l = [], edges = new Map();
    for (const t of tris) {
      const q = t.p.map((v) => v.map((x) => x / size)), n = unit(cross(sub(q[1], q[0]), sub(q[2], q[0])));
      if (!n.some(Boolean)) continue;
      for (const v of q) f.push(...v, ...n, t.kind);
      for (let i = 0; i < 3; i++) { const j = (i + 1) % 3, k = [key(t.p[i]), key(t.p[j])].sort().join("|"), e = edges.get(k); if (e) e.n.push(n); else edges.set(k, { a: q[i], b: q[j], n: [n], kind: t.kind }); }
    }
    for (const { a, b, n, kind: of } of edges.values()) {
      // Only edges where the shape really bends; on a round tower not those that run up it.
      const bend = n.length < 2 ? 1 : 1 - Math.min(...n.slice(1).map((m) => m[0] * n[0][0] + m[1] * n[0][1] + m[2] * n[0][2]));
      if (bend < (of === 1 ? 0.004 : 0.09) || (of === 0 && bend < 0.16 && Math.abs(a[2] - b[2]) > 0.02)) continue;
      for (const [p, o, side, way] of [[a, b, -1, 1], [a, b, 1, 1], [b, a, -1, -1], [b, a, -1, -1], [a, b, 1, 1], [b, a, 1, -1]]) l.push(...p, ...o, side, way, of === 1 && bend < 0.09 ? 1.4 : of);
    }
    return { fill: upload(fill, f, [["p", 3], ["n", 3], ["k", 1]]), line: upload(line, l, [["p", 3], ["o", 3], ["side", 2], ["k", 1]]) };
  }
  /** Draws it over the whole picture, `size` canvas pixels wide. `view`: its directions on the screen, `d`: canvas pixels
   *  per map pixel, `t`: seconds, for the wandering light. */
  return function draw(kind, { view, size, d, t, system }) {
    if (!made.has(kind)) made.set(kind, make(kind));
    const m = made.get(kind), [mid, hi, lo] = LIGHT[/\bpyro\b/i.test(system ?? "") ? "fire" : "blue"].map(rgb), near = Math.min(1, size / d / 500);
    const use = (p, part) => { const a = p.at; gl.useProgram(p.p); gl.bindVertexArray(part.vao); gl.uniformMatrix3fv(a.view, false, view); gl.uniform2f(a.scale, 0.97, 0.97); gl.uniform3fv(a.mid, mid); gl.uniform3fv(a.hi, hi); gl.uniform1f(a.t, t); return a; };
    const lines = (o) => { const a = use(line, m.line); gl.uniform2f(a.size, size, size); gl.uniform1f(a.w, (1 + 1.7 * near) * d); gl.uniform1f(a.o, o * (0.55 + 0.45 * near)); gl.blendFunc(gl.ONE, gl.ONE); gl.depthMask(false); gl.drawArrays(gl.TRIANGLES, 0, m.line.n); gl.depthMask(true); };
    // Lines at the back shine through a little, then the see-through body, then the lines in front.
    gl.enable(gl.BLEND); gl.disable(gl.DEPTH_TEST); lines(0.1); gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LEQUAL);
    const a = use(fill, m.fill); gl.uniform3fv(a.lo, lo); gl.uniform1f(a.px, d);
    gl.colorMask(false, false, false, false); gl.drawArrays(gl.TRIANGLES, 0, m.fill.n); gl.colorMask(true, true, true, true);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.drawArrays(gl.TRIANGLES, 0, m.fill.n);
    lines(0.85);
    gl.bindVertexArray(null); gl.disable(gl.BLEND); gl.depthFunc(gl.LESS);
  };
}
