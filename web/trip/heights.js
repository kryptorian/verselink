// Hills and mountains on the planet map: from the heights the player's own positions gave (nav/heights.rs),
// filled in between and fading out the further a place is from a measured one: colours by height, its own
// for each kind of world, with lines of the same height like on a hiking map.
import { fromLatLon, latLon } from "./globe.js";
import { n1 } from "./chartkit.js";

/** Colours by height for each kind of world (WORLDS in ground.js): the lowest ground of the planet first, the
 *  highest last, [share of the way up, colour]. Only heights: a colour says nothing about water or plants. */
const SCALES = {
  // Like a relief map: deep teal, green, tan and brown, pale peaks. Also for planets of no known kind.
  green: [[0, "#103f44"], [0.1, "#14574e"], [0.22, "#227444"], [0.38, "#5c8e42"], [0.52, "#9e964e"], [0.66, "#a87a48"], [0.8, "#8a583e"], [0.9, "#b09482"], [1, "#f0ece6"]],
  ocean: [[0, "#0f4a57"], [0.07, "#2b7a72"], [0.13, "#c9b77c"], [0.22, "#6f9a4e"], [0.45, "#3f7443"], [0.65, "#80764a"], [0.83, "#957862"], [1, "#f2efe8"]],
  desert: [[0, "#3a2430"], [0.18, "#713a30"], [0.38, "#ad6236"], [0.58, "#d2934c"], [0.78, "#e8c684"], [1, "#fff6df"]],
  ice: [[0, "#232c52"], [0.22, "#3c5a86"], [0.44, "#6596b0"], [0.64, "#a0c8d2"], [0.82, "#d6e6ec"], [1, "#ffffff"]],
  lava: [[0, "#8e2f12"], [0.1, "#6a1f16"], [0.26, "#37191d"], [0.5, "#55444a"], [0.75, "#8d7d78"], [1, "#e2d8ce"]],
  rock: [[0, "#2a3038"], [0.25, "#574c48"], [0.5, "#8d7058"], [0.74, "#bb9d78"], [1, "#f1e8d8"]],
  barren: [[0, "#232a3c"], [0.3, "#4a5568"], [0.55, "#7c868c"], [0.78, "#b5b7b1"], [1, "#f6f4ec"]],
  // For the look with height lines: green valleys, yellow slopes, orange tops, on every planet.
  lines: [[0, "#1f6b46"], [0.16, "#4f8f45"], [0.34, "#a3b04c"], [0.52, "#dcc163"], [0.7, "#e29a4a"], [0.86, "#cf6f36"], [1, "#b4512c"]],
  city: [[0, "#1c2b3c"], [0.3, "#3b5d6a"], [0.55, "#7d8078"], [0.78, "#ba9a68"], [1, "#f5e4bc"]],
};
/** The bare ground of each kind of world by height, dark in the low places and pale on top: our guess, the game
 *  gives heights only. */
const SOILS = {
  green: [[0, "#2e2f26"], [0.35, "#5a5740"], [0.65, "#87795c"], [1, "#d3cab8"]], ocean: [[0, "#4a4a3c"], [0.3, "#857a5c"], [0.65, "#8d8468"], [1, "#dcd6c6"]],
  desert: [[0, "#4a2c22"], [0.4, "#8a5a38"], [0.7, "#b98a58"], [1, "#ecd2a4"]], ice: [[0, "#3c4c60"], [0.45, "#6d8498"], [0.75, "#a2b6c2"], [1, "#dce6ea"]],
  lava: [[0, "#1c1618"], [0.4, "#3a2c2c"], [0.7, "#665450"], [1, "#b8a69e"]], rock: [[0, "#332729"], [0.55, "#7f574a"], [1, "#ccad99"]],
  barren: [[0, "#2b2c30"], [0.5, "#66666a"], [1, "#c4c2bc"]], city: [[0, "#26282c"], [0.5, "#5e5c58"], [1, "#b8ac98"]],
};
const rgbOf = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const ready = (all) => Object.fromEntries(Object.entries(all).map(([k, l]) => [k, l.map(([a, c]) => [a, rgbOf(c)])])), READY = ready(SCALES), BARE = ready(SOILS);
/** The colours for a kind of world. */
export const soilOf = (world) => BARE[world === "gas" ? "desert" : world] ?? BARE.rock;
export const scaleOf = (world) => READY[world === "gas" ? "desert" : world] ?? READY.green;
export function heatColour(t, scale) {
  const x = Math.max(0, Math.min(1, t)), i = Math.max(1, scale.findIndex(([a]) => a >= x)), [a, from] = scale[i - 1], [b, to] = scale[i];
  return from.map((v, k) => v + ((to[k] - v) * (x - a)) / (b - a));
}
/** The colours as a strip for the graphics card. */
const strips = new Map();
export function heatRamp(scale) {
  if (!strips.has(scale)) {
    const s = document.createElement("canvas"), c = s.getContext("2d"), img = c.createImageData(256, 1);
    for (let i = 0; i < 256; i++) img.data.set([...heatColour(i / 255, scale), 255], i * 4);
    s.width = 256; s.height = 1; c.putImageData(img, 0, 0); strips.set(scale, s);
  }
  return strips.get(scale);
}
/** Where a height between the lowest and the highest lies on the scale. */
const along = (t) => Math.max(0, t) ** 0.85;
export const heatBar = (scale) => `linear-gradient(90deg, ${[0, 0.08, 0.15, 0.25, 0.4, 0.55, 0.7, 0.85, 1].map((t) => `rgb(${heatColour(along(t), scale).map(Math.round)}) ${t * 100}%`).join(", ")})`;
export const metres = (h) => `${h < 0 ? "−" : ""}${Math.abs(Math.round(h)).toLocaleString("en-US")} m`;

/** The heights ready to use: `list` = [latitude, longitude, metres], `radius` of the planet in metres. */
export function makeHeights(list, radius) {
  const ps = list.map(([lat, lon, h]) => ({ ...fromLatLon({ lat, lon, r: 1 }), lat, lon, h }));
  // Each counts as far as the next ones are, so a few far apart still make a mountain, and many close
  // together keep their detail.
  for (const p of ps) {
    const d = [Infinity, Infinity, Infinity]; // to the three nearest, squared
    for (const q of ps) {
      const x = (p.x - q.x) ** 2 + (p.y - q.y) ** 2 + (p.z - q.z) ** 2;
      if (q === p || x >= d[2]) continue;
      d[2] = x; d.sort((a, b) => a - b);
    }
    const third = d.findLast((x) => x < Infinity) ?? 0;
    p.reach = Math.min(40000, Math.max(1500, 1.3 * Math.sqrt(third) * radius)) / radius;
  }
  // A smooth hill through the points: first the wide shape, then twice what is still off at the points,
  // closer around each. It depends on the place alone, so it's the same at every zoom, and it never
  // dips between two high points that nothing says it dips between.
  const WIDTH = [1.35, 0.8, 0.45], off = ps.map((p) => [p.h, 0, 0]), wide2 = WIDTH.map((w) => w * w);
  const level = (k, x, y, z, from) => {
    let sum = 0, all = 0;
    for (const p of from) {
      const d2 = ((p.x - x) ** 2 + (p.y - y) ** 2 + (p.z - z) ** 2) / (p.reach * p.reach * wide2[k]);
      if (d2 < 1) { const w = (1 - d2) ** 3; sum += w * p.off[k]; all += w; }
    }
    return all ? sum / (all + (k ? 0.12 : 0)) : 0;
  };
  ps.forEach((p, i) => { p.off = off[i]; });
  for (let k = 1; k < 3; k++) { const was = ps.map((p) => p.off[k - 1] - level(k - 1, p.x, p.y, p.z, ps)); ps.forEach((p, i) => { p.off[k] = was[i]; }); }
  // How much the ground rises and falls around each point.
  for (const p of ps) {
    let lo = p.h, hi = p.h;
    for (const q of ps) if ((p.x - q.x) ** 2 + (p.y - q.y) ** 2 + (p.z - q.z) ** 2 < (2 * p.reach) ** 2) { lo = Math.min(lo, q.h); hi = Math.max(hi, q.h); }
    p.rugged = hi - lo;
  }
  /** Height at a place on the unit ball, how sure (0 to 1), how far the nearest point is (0: at it) and how rugged it is there (metres). */
  function at(x, y, z, from = ps) {
    let sum = 0, all = 0, near = 1, rugged = 0;
    const part = [];
    for (const p of from) {
      const d2 = ((p.x - x) ** 2 + (p.y - y) ** 2 + (p.z - z) ** 2) / (p.reach * p.reach);
      if (d2 >= wide2[0]) continue;
      part.push(p);
      const w = (1 - d2 / wide2[0]) ** 3;
      sum += w * p.h; all += w; rugged += w * p.rugged; near = Math.min(near, Math.sqrt(d2));
    }
    if (near >= 1 || !all) return null;
    return { h: sum / all + level(1, x, y, z, part) + level(2, x, y, z, part), sure: Math.min(1, (1 - near) * 2.2), gap: near, rugged: rugged / all };
  }
  return { points: ps, low: Math.min(...ps.map((p) => p.h)), high: Math.max(...ps.map((p) => p.h)), at: ({ lat, lon }) => { const p = fromLatLon({ lat, lon, r: 1 }), v = at(p.x, p.y, p.z); return v && v.sure > 0.6 ? v.h : null; }, raw: at };
}

/** The hills worth a number, highest first: `list` = [{ h, x, y }] on the map. Each is the highest around,
 *  stands clearly over the ground there, and isn't much like a hill already named nearby. */
export function namedHills(list, span) {
  const NEAR = 110, WIDE = 300, stands = Math.max(40, span * 0.12), out = [], far = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);
  for (const o of [...list].sort((a, b) => b.h - a.h)) {
    if (out.length >= 10) break;
    if (out.some((q) => far(q, o) < (q.h - o.h < stands ? WIDE : NEAR))) continue;
    let low = Infinity, top = true;
    for (const q of list) if (far(q, o) < NEAR) { low = Math.min(low, q.h); if (q.h > o.h) { top = false; break; } }
    if (top && o.h - low >= stands) out.push(o);
  }
  return out;
}

const pic = document.createElement("canvas");
/** The heights at points spread over the map (W x H map pixels), or null where none are known.
 *  `ball(x, y)`: the place on the unit ball under a point of the map, or null beside it;
 *  `more`: how much further it reaches than seen from above. */
export function heightGrid(heights, { W, H, ball, pxPerRad, middle }, more = 1) {
  const seen = heights.points.filter((p) => (p.x * middle.x + p.y * middle.y + p.z * middle.z) > -0.05).filter((p) => { const q = Math.hypot(p.x - middle.x, p.y - middle.y, p.z - middle.z); return (q - p.reach) * pxPerRad < Math.hypot(W, H) / 2 * more; });
  if (!seen.length) return null;
  // Map pixels per point worked out: fewer points where there are many heights to go through.
  const cell = Math.min(24, 9 * Math.max(1, Math.sqrt(seen.length / 200))), gw = Math.ceil(W / cell) + 1, gh = Math.ceil(H / cell) + 1;
  const h = new Float32Array(gw * gh).fill(NaN), sure = new Float32Array(gw * gh), at = new Array(gw * gh);
  let low = Infinity, high = -Infinity;
  for (let j = 0; j < gh; j++) for (let i = 0; i < gw; i++) {
    const n = j * gw + i, b = ball(i * cell, j * cell), v = b && heights.raw(b.x, b.y, b.z, seen);
    if (!v) continue;
    h[n] = v.h; sure[n] = v.sure; at[n] = b; low = Math.min(low, v.h); high = Math.max(high, v.h);
  }
  return low > high ? null : { h, sure, at, gw, gh, cell, low, high, W, H };
}
/** The same grid from the ground as it is drawn (relief.js), quick to work out; for the numbers on it. */
export function drawnGrid(relief, { W, H, ball }) {
  const cell = 24, gw = Math.ceil(W / cell) + 1, gh = Math.ceil(H / cell) + 1, h = new Float32Array(gw * gh).fill(NaN), sure = new Float32Array(gw * gh), at = new Array(gw * gh);
  let low = Infinity, high = -Infinity;
  for (let j = 0; j < gh; j++) for (let i = 0; i < gw; i++) {
    const n = j * gw + i, b = ball(i * cell, j * cell), v = b && relief.both(b);
    if (!v || v.sure < 0.05) continue;
    h[n] = v.h + relief.base; sure[n] = v.sure; at[n] = b; low = Math.min(low, h[n]); high = Math.max(high, h[n]);
  }
  return low > high ? null : { h, sure, at, gw, gh, cell, low, high, W, H };
}
/** Fills `c` with one colour per point of the grid, soft in between; `colour(n, dx, dy)`: [r, g, b] (to
 *  255) or null; dx, dy: how much the ground rises to that point from the ones before it. */
function fill(c, { h, sure, gw, gh, cell }, strong, colour) {
  pic.width = gw; pic.height = gh;
  const g = pic.getContext("2d"), img = g.createImageData(gw, gh), rise = (a, b) => (Number.isNaN(b ?? NaN) ? 0 : a - b);
  for (let n = 0; n < h.length; n++) {
    if (Number.isNaN(h[n])) continue;
    const col = colour(n, n % gw ? rise(h[n], h[n - 1]) : 0, rise(h[n], h[n - gw]));
    if (col) img.data.set([...col, 255 * strong * sure[n]], n * 4);
  }
  g.putImageData(img, 0, 0);
  c.save(); c.imageSmoothingEnabled = true; c.imageSmoothingQuality = "high";
  c.drawImage(pic, 0, 0, gw, gh, -cell / 2, -cell / 2, gw * cell, gh * cell);
  c.restore();
}
/** Ground that differs less than this (metres) doesn't use all the colours: flat land looks flat. */
export const HEAT_SPAN = 200;
const NEAR_SPAN = 60; // the same for the ground in view, up close
/** The heights the colours go over: { low, high } of the ground in view, `half` radians around `look`, so small
 *  hills show between big mountains elsewhere. Round numbers, and `was` stays while it still fits, so the
 *  colours don't change with every step. */
export function heatRange(heights, look, half, was) {
  const m = fromLatLon({ ...look, r: 1 }), far = (p) => Math.hypot(p.x - m.x, p.y - m.y, p.z - m.z), reach = 2 * Math.sin(Math.min(Math.PI / 2, half) / 2);
  const by = heights.points.map((p) => [far(p), p.h]).sort((a, b) => a[0] - b[0]), hs = by.filter(([d], i) => d <= reach || i < 8).map(([, h]) => h);
  const whole = { low: heights.low, high: Math.max(heights.high, heights.low + HEAT_SPAN) };
  if (hs.length === by.length) return whole;
  const lo = Math.min(...hs), hi = Math.max(...hs), need = Math.max(NEAR_SPAN, hi - lo);
  if (was && lo >= was.low && hi <= was.high && need > (was.high - was.low) * 0.45) return was;
  const step = [5, 10, 20, 50, 100, 200, 500].find((s) => need / s <= 14) ?? 1000, low = Math.floor(lo / step) * step;
  return { low, high: Math.max(low + NEAR_SPAN, Math.ceil(hi / step) * step) };
}
/** The colours by height, from `low` to `high` (heatRange). `flat`: without light and shade. */
export function paintHeat(c, grid, low, high, scale, flat = false) {
  c.clearRect(0, 0, c.canvas.width, c.canvas.height);
  const steep = Math.max(60, grid.high - grid.low) / 9, span = Math.max(1, high - low);
  fill(c, grid, 0.92, (n, dx, dy) => { const light = flat ? 1 : 1 + Math.max(-0.35, Math.min(0.3, (dx + dy) / steep)); return heatColour(along((grid.h[n] - low) / span), scale).map((v) => v * light); });
}

/** Numbers at round heights over ground that really differs: [{ h, b }], b the place on the unit ball.
 *  `on(b)`: where that is on the map, or null. `least`: metres between two numbers at least. */
export function roundHeights(grid, on, least) {
  const { h, sure, at, gw, gh, low, high, W, H } = grid, range = high - low;
  if (range < 80) return [];
  const step = [20, 50, 100, 200, 500, 1000, 2000].find((s) => s >= least && range / s <= 7) ?? 5000, out = [];
  for (let v = Math.ceil(low / step) * step; v <= high; v += step) {
    const all = [];
    for (let j = 0; j < gh; j++) for (let i = 0; i < gw - 1; i++) {
      const n = j * gw + i;
      if ((h[n] < v) !== (h[n + 1] < v) && Math.min(sure[n], sure[n + 1]) > 0.6) all.push(n);
    }
    // Spread along the line, always the same ones for the same view.
    all.sort((a, b) => ((a * 7919) % 1009) - ((b * 7919) % 1009));
    let said = 0;
    for (const n of all.slice(0, 60)) {
      if (said >= 3) break;
      const s = on(at[n]);
      if (!s || s.x < 40 || s.x > W - 40 || s.y < 30 || s.y > H - 30 || out.some((o) => Math.hypot(o.x - s.x, (o.y - s.y) * 1.6) < (o.h === v ? 230 : 75))) continue;
      out.push({ h: v, b: at[n], x: s.x, y: s.y }); said++;
    }
  }
  return out;
}

/** Lines of the same height through the grid, every fifth thicker. */
export function heightLines({ h: grid, sure, gw, gh, low, high, cell: CELL }) {
  const step = [5, 10, 20, 50, 100, 200, 500, 1000, 2000].find((s) => (high - low) / s <= 14) ?? 5000;
  let thin = "", thick = "";
  for (let h = Math.ceil(low / step) * step; h <= high; h += step) {
    const main = Math.round(h / step) % 5 === 0;
    let d = "";
    for (let j = 0; j < gh - 1; j++) for (let i = 0; i < gw - 1; i++) {
      const n = j * gw + i, v = [grid[n], grid[n + 1], grid[n + gw + 1], grid[n + gw]];
      if (v.some(Number.isNaN) || Math.min(sure[n], sure[n + gw + 1]) < 0.35) continue;
      const at = [];
      for (let e = 0; e < 4; e++) {
        const a = v[e], b = v[(e + 1) % 4];
        if ((a < h) === (b < h)) continue;
        const t = (h - a) / (b - a), [x, y] = [[i + t, j], [i + 1, j + t], [i + 1 - t, j + 1], [i, j + 1 - t]][e];
        at.push(`${n1(x * CELL)} ${n1(y * CELL)}`);
      }
      for (let k = 0; k + 1 < at.length; k += 2) d += `M${at[k]}L${at[k + 1]}`;
    }
    if (main) thick += d; else thin += d;
  }
  return `<path d="${thin}" class="ht-line"/><path d="${thick}" class="ht-line main"/>`;
}

/** Caves as dabs of dark ground: every position in one with the way between, uneven like rock. */
export function caveDabs(caves, radius) {
  const out = [], floor = [];
  for (const { ways } of caves) for (const way of ways) way.forEach(([lat, lon], i) => {
    const r = (i ? 45 : 60) / radius;
    out.push([lat, lon, r * 1.35, "cave-rim"]); floor.push([lat, lon, r, "cave"]);
    if (!i) return;
    const [a, o] = way[i - 1], far = Math.hypot(lat - a, (lon - o) * Math.cos(lat)), n = Math.min(60, Math.ceil(far / (18 / radius)));
    for (let k = 1; k < n; k++) floor.push([a + ((lat - a) * k) / n, o + ((lon - o) * k) / n, (20 + 9 * Math.sin(k * 2.4 + i)) / radius, "cave"]);
  });
  return [...out, ...floor];
}
