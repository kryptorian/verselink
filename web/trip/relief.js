// Hills and mountains that stand up on the planet: from the heights the player's own positions gave
// (heights.js). Between them the shape is made up: ridges and valleys that fit how steep the ground is
// there. Our own drawing, not the game's terrain. sphere.js draws it; here it is worked out bit by bit
// for the piece of the planet in view, so the map never stops.
import { fromLatLon } from "./globe.js";
import { step as goOn } from "./ground.js";

const ROUGH = 97; // points along a side: heights worked out
export const FINE = 256; // and drawn
const SLICE = 9; // ms of work at a time

// Value noise in space, always the same for the same place.
const hash = (x, y, z) => { let n = Math.imul(x, 73856093) ^ Math.imul(y, 19349663) ^ Math.imul(z, 83492791); n = Math.imul(n ^ (n >>> 13), 1274126177); return ((n ^ (n >>> 16)) & 65535) / 65535; };
export function noise(x, y, z) {
  const i = Math.floor(x), j = Math.floor(y), k = Math.floor(z), s = (t) => t * t * (3 - 2 * t), u = s(x - i), v = s(y - j), w = s(z - k), m = (a, b, t) => a + (b - a) * t;
  return m(m(m(hash(i, j, k), hash(i + 1, j, k), u), m(hash(i, j + 1, k), hash(i + 1, j + 1, k), u), v), m(m(hash(i, j, k + 1), hash(i + 1, j, k + 1), u), m(hash(i, j + 1, k + 1), hash(i + 1, j + 1, k + 1), u), v), w);
}
/** Ridges and valleys, about -0.4 to 0.5, the widest `size` metres and none finer than `finest`. */
function ridges(x, y, z, size, finest) {
  let f = 1 / size, a = 0.55, sum = 0, last = 1;
  const wx = noise(x * f + 9, y * f, z * f) - 0.5, wy = noise(x * f, y * f + 31, z * f) - 0.5;
  x += wx * size * 0.9; y += wy * size * 0.9;
  for (let o = 0; o < 7 && 1 / f > finest; o++) {
    const r = 1 - Math.abs(2 * noise(x * f + o * 17, y * f, z * f - o * 5) - 1), q = r * r * last;
    sum += a * (q - 0.42); last = Math.min(1, 0.35 + q); a *= 0.48; f *= 2.07;
  }
  return sum;
}
const dot = (a, b) => a.x * b.x + a.y * b.y + a.z * b.z;

/** Ground nobody measured lies about as high as the measured ground around it and sinks gently to the
 *  base further away, so a strip flown over high ground is no wall. (x, y, z) => metres over the base. */
function beyond(heights, radius, base) {
  const groups = new Map(), near = Math.max(60_000, heights.apart * 8) / radius;
  for (let size = Math.max(2_000, heights.apart * 2) / radius; ; size *= 1.6) {
    groups.clear();
    for (const p of heights.points) {
      const k = `${Math.floor(p.x / size)},${Math.floor(p.y / size)},${Math.floor(p.z / size)}`, g = groups.get(k) ?? groups.set(k, { x: 0, y: 0, z: 0, h: 0, n: 0 }).get(k);
      g.x += p.x; g.y += p.y; g.z += p.z; g.h += p.h; g.n++;
    }
    if (groups.size <= 150) break;
  }
  const all = [...groups.values()].map((g) => ({ x: g.x / g.n, y: g.y / g.n, z: g.z / g.n, h: g.h / g.n - base })), soft = (0.02 * near) ** 2;
  return (x, y, z) => {
    let sum = 0, w = 0, least = Infinity;
    for (const g of all) { const d = (g.x - x) ** 2 + (g.y - y) ** 2 + (g.z - z) ** 2, k = 1 / (d + soft) ** 1.5; sum += k * g.h; w += k; if (d < least) least = d; }
    return (sum / w) * Math.exp(-least / (near * near));
  };
}

/** One square piece of the planet: heights over `base` in metres and how sure they are, `half` radians
 *  from its middle to each side. Worked out a slice at a time: next() until done. */
function* piece(heights, radius, mid, half, base, sea, far) {
  const C = ROUGH, F = FINE, m = fromLatLon({ ...mid, r: 1 }), list = heights.points.filter((p) => 2 * Math.asin(Math.min(1, Math.hypot(p.x - m.x, p.y - m.y, p.z - m.z) / 2)) < half * 1.45 + p.reach * 1.4);
  // East and north there, to find a place on the piece again.
  const east = { x: -Math.sin(mid.lon), y: Math.cos(mid.lon), z: 0 }, north = { x: -Math.sin(mid.lat) * Math.cos(mid.lon), y: -Math.sin(mid.lat) * Math.sin(mid.lon), z: Math.cos(mid.lat) };
  const out = { mid: m, east, north, half, base, data: new Float32Array(F * F * 2), high: 0, low: 0 };
  const place = (x, y) => { const d = Math.hypot(x, y); return d ? goOn(mid, Math.atan2(x, y), d * half) : mid; }; // x: east, y: north, -1 to 1
  const rough = new Array(C * C).fill(null), wide0 = new Float32Array(C * C);
  for (let j = 0; j < C; j++) {
    for (let i = 0; i < C; i++) { const b = fromLatLon({ ...place((i / (C - 1)) * 2 - 1, 1 - (j / (C - 1)) * 2), r: 1 }), v = heights.raw(b.x, b.y, b.z, list); if (v) rough[j * C + i] = v; wide0[j * C + i] = far(b.x, b.y, b.z); }
    yield;
  }
  const range = heights.high - heights.low, place1 = (i, j) => Math.max(0, Math.min(C - 1, j)) * C + Math.max(0, Math.min(C - 1, i)), at = (i, j) => rough[place1(i, j)];
  const H = (i, j) => { const n = place1(i, j), v = rough[n], s = v ? Math.min(1, v.sure) : 0; return wide0[n] * (1 - s) + (v ? (v.h - base) * s : 0); };
  const fine = (2 * half * radius) / (F - 1), wide = Math.max(300, Math.min(4000, heights.apart * 0.7));
  const curve = (a, b, c, d, t) => b + 0.5 * t * (c - a + t * (2 * a - 5 * b + 4 * c - d + t * (3 * (b - c) + d - a)));
  for (let j = 0; j < F; j++) {
    for (let i = 0; i < F; i++) {
      const u = (i / (F - 1)) * (C - 1), v = (j / (F - 1)) * (C - 1), a = Math.min(C - 2, Math.floor(u)), b = Math.min(C - 2, Math.floor(v)), s = u - a, t = v - b;
      if (!at(a, b) && !at(a + 1, b) && !at(a, b + 1) && !at(a + 1, b + 1)) {
        const h = (H(a, b) * (1 - s) + H(a + 1, b) * s) * (1 - t) + (H(a, b + 1) * (1 - s) + H(a + 1, b + 1) * s) * t;
        out.data[(j * F + i) * 2] = h; out.high = Math.max(out.high, h); out.low = Math.min(out.low, h);
        continue;
      }
      const mix = (k, none) => { const g = (x, y) => at(x, y)?.[k] ?? none; return (g(a, b) * (1 - s) + g(a + 1, b) * s) * (1 - t) + (g(a, b + 1) * (1 - s) + g(a + 1, b + 1) * s) * t; };
      const row = (y) => curve(H(a - 1, y), H(a, y), H(a + 1, y), H(a + 2, y), s), sure = mix("sure", 0), gap = mix("gap", 1);
      let h = curve(row(b - 1), row(b), row(b + 1), row(b + 2), t);
      // Ridges between the points, by how rugged it is around here: small, so they never look like a
      // hill or a hole nobody measured, and the same at every zoom.
      const amp = Math.min(0.2 * mix("rugged", 0), 0.12 * range) * sure * Math.min(1, gap * 4);
      const w = fromLatLon({ ...place((i / (F - 1)) * 2 - 1, 1 - (j / (F - 1)) * 2), r: radius });
      h += ridges(w.x, w.y, w.z, wide, fine * 1.5) * amp;
      if (sea) h = Math.max(h, 0); // the sea lies flat
      out.data.set([h, sure], (j * F + i) * 2);
      out.high = Math.max(out.high, h); out.low = Math.min(out.low, h);
    }
    yield;
  }
  return out;
}

/** `redraw()`: another piece is ready. */
export function makeRelief(redraw) {
  let heights = null, far = null, radius = 1, sea = false, base = 0, pieces = [null, null], work = null, timer = 0; // pieces: around you, and the planet's whole side
  const angle = (a, b) => Math.acos(Math.max(-1, Math.min(1, dot(a, b))));
  function go() {
    timer = 0;
    if (!work) return;
    const end = performance.now() + SLICE;
    let s;
    do s = work.run.next(); while (!s.done && performance.now() < end);
    if (s.done) { pieces = pieces.map((p, i) => (i === work.i ? s.value : p)); work = null; redraw(); } else timer = setTimeout(go, 0);
  }
  /** Is this piece good enough to look at that much (radians) around m? */
  const fits = (p, m, half) => p && angle(p.mid, m) < p.half * 0.35 && half < p.half * 1.05 && half > p.half * 0.4;
  return {
    set(h, r, s) {
      if (h === heights && r === radius && s === sea) return;
      [heights, radius, sea] = [h, r, s];
      pieces = [null, null]; work = null;
      if (!h) return;
      const all = h.points.map((p) => p.h).sort((a, b) => a - b), near = h.points.map((p) => p.reach).sort((a, b) => a - b);
      [h.low, h.high, h.apart] = [all[0], all.at(-1), (near[near.length >> 1] * r) / 1.3];
      // The ball itself is the sea, or else ground of the usual height: a planet without water can lie
      // kilometres over its zero.
      base = s ? 0 : all[all.length >> 1];
      far = beyond(h, r, base);
    },
    /** What to draw around `look` ({ lat, lon }) with this much of the planet in view; begins the work for it. */
    pieces(look, half) {
      if (!heights) return [];
      const m = fromLatLon({ ...look, r: 1 }), want = [[0, Math.min(1.5, half * 1.25)], [1, 1.5]].filter(([i, w]) => !(i ? pieces[1] && angle(pieces[1].mid, m) < 0.6 : w < 1.2 ? fits(pieces[0], m, half) : true));
      const next = want.sort((a, b) => b[0] - a[0]).find(([i]) => i === 0 || !pieces[1] || half > 0.5) ?? null;
      if (next && !(work && work.i === next[0] && angle(work.mid, m) < next[1] * 0.2 && Math.abs(Math.log(work.half / next[1])) < 0.4)) {
        work = { i: next[0], mid: m, half: next[1], run: piece(heights, radius, look, next[1], base, sea, far) };
      }
      if (work && !timer) timer = setTimeout(go, 0);
      return pieces.filter(Boolean);
    },
    /** The height drawn at a place, over the ball, in metres. */
    at(place) { return this.both(fromLatLon({ ...place, r: 1 })).h; },
    /** The same at a point of the unit ball, and how sure it is. */
    both(p) {
      let sum = 0, sure = 0, left = 1;
      for (const o of pieces) {
        if (!o) continue;
        const x = dot(p, o.east), y = dot(p, o.north), l = Math.hypot(x, y), d = Math.atan2(l, dot(p, o.mid)), k = l ? d / l / o.half : 1;
        // The finer piece fades into the wide one at its edge, just as sphere.js draws it.
        const e = Math.max(0, Math.min(1, (Math.max(Math.abs(x * k), Math.abs(y * k)) - 0.86) / 0.12)), part = left * (1 - e * e * (3 - 2 * e));
        if (part <= 0) continue;
        const u = ((x * k + 1) / 2) * (FINE - 1), v = ((1 - y * k) / 2) * (FINE - 1), i = Math.min(FINE - 2, Math.floor(u)), j = Math.min(FINE - 2, Math.floor(v)), a = u - i, b = v - j, h = (n) => o.data[n * 2], n = j * FINE + i;
        sum += part * ((h(n) * (1 - a) + h(n + 1) * a) * (1 - b) + (h(n + FINE) * (1 - a) + h(n + FINE + 1) * a) * b); sure += part * o.data[n * 2 + 1]; left -= part;
      }
      return { h: sum, sure };
    },
    /** How many times higher than real to draw it with `view` metres in view: the same at every zoom
     *  close up, so a mountain keeps its shape, and more from far off, where it would be a speck. */
    times(view) {
      if (!heights) return 1;
      const range = Math.max(150, heights.high - heights.low), near = Math.max(1.4, Math.min(3.5, (1.6 * heights.apart) / range));
      return Math.max(near, Math.min(12, (0.045 * view) / range));
    },
    /** Metres between two measured places, about. */
    get apart() { return heights?.apart ?? 0; },
    get base() { return base; },
  };
}

