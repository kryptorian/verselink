// Small solid models for the map of space: a station, rocks, a broken ship and a jump point that can be
// looked at from every side. Our own shapes, made of flat faces, shaded by the light of the star; they stand
// for what is there and don't copy how it looks in the game.

import { dice } from "./artwork.js";

const n1 = (v) => v.toFixed(1), TAU = Math.PI * 2;
const unit = (v) => { const l = Math.hypot(...v) || 1; return v.map((x) => x / l); };
const normal = (p) => { const [a, b, c] = p, u = b.map((v, i) => v - a[i]), w = c.map((v, i) => v - a[i]); return unit([u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]]); };

// ---- shapes: lists of faces { p: corners, seen from outside against the clock, fill: [r, g, b], glow }
const face = (p, fill, glow = false) => ({ p, fill, glow, n: normal(p) });
/** Rings of as many points each, one after the other: walls between them and a lid at both ends. */
function tube(rings, fill, lids = true) {
  const out = [];
  for (let k = 1; k < rings.length; k++) {
    const a = rings[k - 1], b = rings[k], n = a.length;
    for (let i = 0; i < n; i++) { const j = (i + 1) % n; out.push(face([a[i], a[j], b[j], b[i]], fill)); }
  }
  return lids ? [...out, face(rings.at(-1), fill), face([...rings[0]].reverse(), fill)] : out;
}
const circle = (r, z, n, from = 0) => Array.from({ length: n }, (_, i) => { const a = from + (i / n) * TAU; return [Math.cos(a) * r, Math.sin(a) * r, z]; });
/** A box of size w, d, h around x, y, z. */
const box = (x, y, z, w, d, h, fill) => tube([-1, 1].map((s) => [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([i, j]) => [x + (i * w) / 2, y + (j * d) / 2, z + (s * h) / 2])), fill);
/** Moved by `f`, which turns and shifts a point (never mirrors). */
const moved = (faces, f) => faces.map((o) => face(o.p.map(f), o.fill, o.glow));
const spun = (a) => { const c = Math.cos(a), s = Math.sin(a); return ([x, y, z]) => [x * c - y * s, x * s + y * c, z]; };
/** Turned any way at all: around the third, the first and the third axis again. */
const tumbled = (a, b, c) => { const f = spun(a), g = spun(c), cb = Math.cos(b), sb = Math.sin(b); return (p) => { const [x, y, z] = f(p); return g([x, y * cb - z * sb, y * sb + z * cb]); }; };

const HULL = [38, 74, 100], DARK = [22, 48, 68], LAMP = [255, 226, 160], GREEN = [95, 240, 160];
/** A station about 40 from its middle to its edge: a ring with modules, a hub and landing pads. */
function station(name) {
  const rnd = dice(name), arms = 4 + 2 * Math.floor(rnd() * 2), out = [], from = (rnd() * 30 * Math.PI) / 180, N = 28;
  for (let i = 0; i < N; i++) for (let j = 0; j < 6; j++) {
    const at = (a, b) => { const t = (a / N) * TAU, f = (b / 6) * TAU + 0.52, r = 24.5 + 2.9 * Math.cos(f); return [Math.cos(t) * r, Math.sin(t) * r, 2.4 * Math.sin(f)]; };
    out.push(face([at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)], DARK));
  }
  out.push(...tube([circle(3, -15, 10), circle(6.4, -11, 10), circle(10, -5, 10), circle(10, 5, 10), circle(6.4, 10, 10), circle(3.4, 12, 10)], HULL), ...tube([circle(0.9, 12, 5), circle(0.4, 24, 5)], DARK));
  for (let i = 0; i < arms; i++) {
    const put = spun((i / arms) * TAU), part = [...box(0, 15, 0, 3.6, 12, 2.6, DARK), ...box(0, 24.5, 0, 13, 9, 9, i % 2 ? HULL : [50, 92, 122]), ...box(0, 24.5, 6, 6, 5, 3, DARK)];
    for (const x of [-4, 0, 4]) for (const z of [-2, 1.4]) part.push(face([[x + 1, 29.1, z], [x - 1, 29.1, z], [x - 1, 29.1, z + 1.3], [x + 1, 29.1, z + 1.3]], LAMP, true));
    out.push(...moved(part, put));
  }
  for (let i = 0; i < 4; i++) {
    const put = spun(((i + 0.5) / 4) * TAU);
    out.push(...moved([...box(0, 30, 0, 2.6, 8, 1.6, DARK), ...box(0, 37, 0, 13, 7, 1.8, HULL), face([[-1, 36, 1], [1, 36, 1], [1, 38, 1], [-1, 38, 1]], GREEN, true)], put));
  }
  return moved(out, spun(from));
}

/** A station built into a rock: a tower and three pads on top, a dock at its side. */
function rockStation() {
  const LIT = [150, 220, 255], out = moved(LUMPS[0].fine, (p) => p.map((v) => v * 25)).map((o) => ({ ...o, fill: [44, 72, 92] }));
  out.push(...tube([circle(9, 14, 10), circle(9, 24, 10), circle(5, 26, 10), circle(5, 33, 10), circle(2, 35, 10)], HULL), ...tube([circle(0.5, 35, 4), circle(0.2, 40, 4)], DARK), ...box(23, 0, 0, 14, 22, 14, HULL), face([[30.1, -8, -4], [30.1, 8, -4], [30.1, 8, 5], [30.1, -8, 5]], LIT, true), ...box(33, 0, -6, 14, 14, 1, DARK));
  for (let i = 0; i < 3; i++) out.push(...moved([...box(15, 0, 25, 14, 1.6, 1.6, DARK), ...box(24, 0, 25, 7, 7, 1.4, HULL), face([[23, -1, 25.8], [25, -1, 25.8], [25, 1, 25.8], [23, 1, 25.8]], GREEN, true)], spun(0.6 + (i / 3) * TAU)));
  return out;
}

/** A ship about 40 long to each side, broken in two, with loose plates around it. */
function wreck(name) {
  const rnd = dice(name), GREY = [104, 112, 120], RUST = [122, 88, 66], out = [];
  // Along the first axis: six corners at each step, wide and flat.
  const ring = (x, w, h, torn = 0) => [[1, 0], [0.5, 1], [-0.5, 1], [-1, 0], [-0.5, -1], [0.5, -1]].map(([a, b]) => [x + (rnd() - 0.5) * torn, a * w, b * h]);
  const nose = tube([ring(1, 7, 4.6, 6), ring(12, 7.5, 4.6), ring(24, 5, 3.2), ring(33, 1.6, 1)], GREY), tail = tube([ring(-34, 6, 4.4), ring(-24, 9, 5.6), ring(-10, 8.4, 5.2), ring(-1, 7.4, 4.8, 7)], GREY);
  nose.push(...box(20, 0, 4, 6, 4, 2.4, [40, 66, 84]));
  tail.push(...box(-22, 14, 0, 12, 13, 1.4, RUST), ...box(-26, -11.5, 0, 9, 8, 1.4, RUST), ...box(-36, 3, 0, 4, 3.4, 3.4, [58, 46, 40]), ...box(-36, -3, 0, 4, 3.4, 3.4, [58, 46, 40]));
  const a = tumbled(0.32, 0.5, 0), b = tumbled(-0.12, -0.25, 0);
  out.push(...moved(nose, (p) => { const q = a(p); return [q[0] + 5, q[1] + 3, q[2] + 3]; }), ...moved(tail, b));
  for (let i = 0; i < 13; i++) {
    const t = tumbled(rnd() * 6, rnd() * 6, rnd() * 6), at = [(rnd() - 0.4) * 50, (rnd() - 0.5) * 44, (rnd() - 0.5) * 30], s = 0.8 + rnd() * 2.2;
    out.push(...moved(box(0, 0, 0, s * 2.2, s * 1.4, s * 0.35, i % 3 ? GREY : RUST), (p) => t(p).map((v, k) => v + at[k])));
  }
  return moved(out, tumbled(rnd() * 6, 0.25, 0));
}

/** A lump of rock, about 1 from its middle. */
const LUMPS = (() => {
  const g = (1 + Math.sqrt(5)) / 2, V = [[-1, g, 0], [1, g, 0], [-1, -g, 0], [1, -g, 0], [0, -1, g], [0, 1, g], [0, -1, -g], [0, 1, -g], [g, 0, -1], [g, 0, 1], [-g, 0, -1], [-g, 0, 1]].map(unit);
  const F = [[0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8], [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1]];
  return Array.from({ length: 8 }, (_, i) => {
    const rnd = dice(`rock ${i}`), stretch = [1, 0.7 + rnd() * 0.3, 0.6 + rnd() * 0.3], pts = V.map((v) => { const k = 0.74 + rnd() * 0.4; return v.map((x, j) => x * k * stretch[j]); }), t = tumbled(rnd() * 6, rnd() * 6, rnd() * 6);
    // Every edge cut in half: 80 faces, bent outwards.
    const mids = new Map(), mid = (a, b) => { const key = [a, b].sort((x, y) => x - y).join(); if (!mids.has(key)) { const k = 1.06 + rnd() * 0.16; mids.set(key, pts[a].map((x, j) => ((x + pts[b][j]) / 2) * k)); } return mids.get(key); };
    const rough = moved(F.map((f) => face(f.map((j) => pts[j]), [255, 255, 255])), t);
    const fine = moved(F.flatMap(([a, b, c]) => { const x = mid(a, b), y = mid(b, c), z = mid(c, a); return [[pts[a], x, z], [x, pts[b], y], [z, y, pts[c]], [x, y, z]].map((p) => face(p, [255, 255, 255])); }), t);
    return { rough, fine };
  });
})();
const TONES = [[141, 122, 102], [160, 138, 112], [117, 103, 90], [179, 154, 124]];

const kept = new Map();
const model = (what, name) => { const k = `${what} ${name}`; if (!kept.has(k)) { if (kept.size > 60) kept.clear(); kept.set(k, what === "station" ? station(name) : what === "rockstation" ? rockStation() : wreck(name)); } return kept.get(k); };

/** The faces to be seen, the furthest first: { p: [[x, y]] on the map, fill }. `k`: pixels per unit; `sun`: the way to the star. */
function look(faces, cam, sun, k, tone = null) {
  const out = [];
  for (const f of faces) {
    if (cam.to(...f.n).d <= 0.01) continue;
    let d = 0;
    const p = f.p.map((v) => { const q = cam.to(...v); d += q.d; return [q.x * k, -q.y * k]; });
    const light = f.glow ? 1 : 0.42 + 0.95 * Math.max(0, f.n[0] * sun[0] + f.n[1] * sun[1] + f.n[2] * sun[2]) + 0.12 * f.n[2];
    out.push({ p, d: d / p.length + (f.glow ? 0.3 : 0), fill: `rgb(${(tone ?? f.fill).map((c) => Math.round(Math.min(255, Math.max(0, c * light)))).join()})` });
  }
  return out.sort((a, b) => a.d - b.d);
}
const paths = (list, edge) => list.map(({ p, fill }) => `<path d="M${p.map(([x, y]) => `${n1(x)} ${n1(y)}`).join("L")}Z" fill="${fill}" stroke="${edge ?? fill}"/>`).join("");

/** A station or a wreck reaching about `r` pixels around 0, 0. `sun`: the way to the star, x, y, z. */
export function solidArt(what, name, r, cam, sun) {
  return `<g class="solid" stroke-width="${r < 40 ? 0.35 : 0.6}" stroke-linejoin="round">${paths(look(model(what, name), cam, sun, r / 40), what !== "wreck" ? "rgba(169, 228, 255, .42)" : "rgba(223, 232, 240, .25)")}</g>`;
}

/** One rock on a canvas: `n` picks its shape and colour, at x, y, about `r` pixels big. */
export function paintRock(c, n, x, y, r, cam, sun) {
  const lump = LUMPS[n % LUMPS.length], tone = TONES[(n >> 3) % 4];
  for (const { p, fill } of look(r > 16 ? lump.fine : lump.rough, cam, sun, r, tone)) {
    c.beginPath(); p.forEach(([a, b], i) => (i ? c.lineTo(x + a, y + b) : c.moveTo(x + a, y + b))); c.closePath();
    c.fillStyle = c.strokeStyle = fill; c.fill(); c.stroke();
  }
}
/** An asteroid area reaching `r` pixels around 0, 0: rocks all through a flat ball, the nearest on top. */
export function rocksArt(name, r, cam, sun) {
  const rnd = dice(name), rocks = Array.from({ length: Math.min(56, Math.round(r * 0.45)) }, (_, i) => {
    const a = rnd() * TAU, d = r * (0.16 + 0.76 * Math.sqrt(rnd())), z = (rnd() - 0.5) * r * 0.7 * Math.sqrt(1 - (d / r) ** 2);
    return { ...cam.to(Math.cos(a) * d, Math.sin(a) * d, z), size: Math.max(1.2, r * (i % 7 === 0 ? 0.07 + rnd() * 0.05 : 0.016 + rnd() * 0.032)), n: Math.floor(rnd() * 32) };
  }).sort((a, b) => a.d - b.d);
  return `<circle r="${n1(r)}" fill="#c9a27a" fill-opacity=".07" stroke="#c9a27a" stroke-width="1" stroke-opacity=".7" stroke-dasharray="3 5"/>${rocks.map((o) => {
    const at = `translate(${n1(o.x)} ${n1(-o.y)})`, tone = TONES[(o.n >> 3) % 4];
    return `<g transform="${at}" stroke-width=".4">${o.size < 3 ? `<circle r="${n1(o.size)}" fill="rgb(${tone})"/>` : paths(look(LUMPS[o.n % 8][o.size > 16 ? "fine" : "rough"], cam, sun, o.size, tone))}</g>`;
  }).join("")}`;
}

/** How big the mouth of a jump point is next to the cloud around it. */
export const MOUTH = 0.028;
/** A jump point reaching about `r` pixels around 0, 0: a wide cloud drawn into arches and dark strands by a small
 *  bright mouth in its middle. `colours`: the lightest first (systems.js); `id`: makes its gradients its own;
 *  `mouth`: wider where it is only a picture (the Trade page). */
export function gateArt(name, r, cam, [hi, mid, lo], id, mouth = MOUTH) {
  const spots = `<defs><radialGradient id="${id}g"><stop offset="0" stop-color="${mid}" stop-opacity=".62"/><stop offset=".4" stop-color="${mid}" stop-opacity=".26"/><stop offset="1" stop-color="${lo}" stop-opacity="0"/></radialGradient><radialGradient id="${id}h"><stop offset="0" stop-color="#fff"/><stop offset=".16" stop-color="${hi}" stop-opacity=".95"/><stop offset=".42" stop-color="${mid}" stop-opacity=".45"/><stop offset="1" stop-color="${mid}" stop-opacity="0"/></radialGradient>`;
  if (r < 14) return `${spots}</defs><circle r="${n1(r * 1.3)}" fill="url(#${id}g)"/><circle r="${n1(Math.max(3.4, r * 0.55))}" fill="url(#${id}h)"/>`;
  const rnd = dice(name), turn = tumbled(rnd() * TAU, 0.5 + rnd() * 0.3, rnd() * TAU), to = (v) => cam.to(...turn(v)), at = (q) => `${n1(q.x)} ${n1(-q.y)}`;
  /** A point on an arch that leaves the mouth, bends out as far as `l` and comes back: `a` around, `t` along it, 0 to 1. */
  const arch = (l, a, t) => { const f = 0.12 + t * (Math.PI - 0.24), d = l * Math.sin(f) ** 2; return [Math.cos(a) * d * Math.sin(f), Math.sin(a) * d * Math.sin(f), d * Math.cos(f) * 1.25]; };
  const run = (l, a, from, till, n = 14) => Array.from({ length: n + 1 }, (_, i) => to(arch(l, a, from + ((till - from) * i) / n)));
  const clouds = Array.from({ length: 11 }, () => { const a = rnd() * TAU, d = r * (0.2 + rnd() * 0.5), q = to([Math.cos(a) * d, Math.sin(a) * d, (rnd() - 0.5) * r * 0.8]), s = r * (0.3 + rnd() * 0.32); return `<circle cx="${n1(q.x)}" cy="${n1(-q.y)}" r="${n1(s)}" fill="url(#${id}g)" opacity="${(0.35 + rnd() * 0.4).toFixed(2)}"/>`; }).join("");
  // Glowing arches that fade the further out they go.
  const arches = Array.from({ length: 58 }, () => {
    const l = r * (0.16 + rnd() * 0.8), a = rnd() * TAU, from = rnd() * 0.12, d = `M${run(l, a, from, from + 0.45 + rnd() * 0.4).map(at).join("L")}`, w = l * (0.02 + rnd() ** 2 * 0.16);
    return `<path d="${d}" stroke-width="${n1(w)}" opacity="${(0.1 + rnd() * 0.3).toFixed(2)}"/>`;
  }).join("");
  // Dark strands: from the mouth outwards on one side, narrow at both ends.
  const strands = Array.from({ length: 16 }, (_, i) => {
    const l = r * (0.4 + rnd() * 0.5), a = rnd() * 2.6 + (i % 4 ? 0 : 3), p = run(l, a, 0.02, 0.26 + rnd() * 0.24, 12), wide = l * (0.012 + rnd() * 0.034), left = [], right = [];
    p.forEach((q, k) => { const b = p[Math.min(p.length - 1, k + 1)], c = p[Math.max(0, k - 1)], x = b.x - c.x, y = b.y - c.y, m = Math.hypot(x, y) || 1, w = wide * Math.sin(((k + 0.3) / p.length) * Math.PI) ** 0.8; left.push({ x: q.x - (y / m) * w, y: q.y + (x / m) * w }); right.unshift({ x: q.x + (y / m) * w, y: q.y - (x / m) * w }); });
    return `<path d="M${[...left, ...right].map(at).join("L")}Z" opacity="${(0.3 + rnd() * 0.35).toFixed(2)}"/>`;
  }).join("");
  const m = r * mouth, ring = m < 5 ? "" : `<circle r="${n1(m)}" fill="#010206"/><path d="M${Array.from({ length: 40 }, (_, i) => { const a = (i / 40) * TAU, q = m * (1 + (rnd() - 0.5) * 0.12); return `${n1(Math.cos(a) * q)} ${n1(Math.sin(a) * q)}`; }).join("L")}Z" fill="none" stroke="${hi}" stroke-width="${n1(Math.max(0.8, m * 0.12))}"/>`;
  return `${spots}<radialGradient id="${id}a" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="${n1(r)}"><stop offset="0" stop-color="${hi}"/><stop offset=".22" stop-color="${mid}"/><stop offset=".6" stop-color="${mid}" stop-opacity=".45"/><stop offset="1" stop-color="${lo}" stop-opacity="0"/></radialGradient><filter id="${id}b" x="-20%" y="-20%" width="140%" height="140%"><feTurbulence type="fractalNoise" baseFrequency="${(3.4 / r).toFixed(4)}" numOctaves="3" seed="${Math.floor(rnd() * 99)}"/><feDisplacementMap in="SourceGraphic" scale="${n1(Math.min(120, r * 0.2))}" xChannelSelector="R" yChannelSelector="G"/><feGaussianBlur stdDeviation="${n1(Math.min(8, r * 0.009))}"/></filter></defs>
    ${clouds}<circle r="${n1(r * 1.25)}" fill="url(#${id}g)" opacity=".5"/><g filter="url(#${id}b)" opacity=".86"><g fill="none" stroke="url(#${id}a)" stroke-linecap="round" stroke-linejoin="round">${arches}</g><g fill="#02060e">${strands}</g></g>
    <circle class="mouth" r="${n1(Math.max(6, m * 4.5))}" fill="url(#${id}h)"/>${ring}`;
}
