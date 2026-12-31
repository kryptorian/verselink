// An estimate of a planet's seas and land for ground nobody has been to yet: rough outlines drawn by hand
// from what players see on the game's star map (Nyx I: a player's four screenshots, Dec 2026). A few points for
// each sea, good to about 5 degrees; the coast between them, the colours and everything else is our own drawing
// (sphere.js). No picture or map file of the game is in here.
import { latLon } from "./globe.js";

/** Longitude and latitude in degrees, longitudes from a middle of our own. `known`: the part of the planet the
 *  outlines cover, west, east; `high`, `green`: red highlands and green lowlands, [lon, lat, half width, half
 *  height]; `marks`: outposts by the name the game gives them, to line it up with the player's own map. */
const PLANETS = {
  "Nyx I": {
    known: [-98, 60],
    seas: [
      [[-83, 20], [-78, 22], [-71, 21], [-69, 17], [-72, 12], [-71, 6], [-74, 1], [-71, -5], [-73, -12], [-79, -17], [-85, -16], [-91, -10], [-93, -1], [-91, 7], [-85, 11], [-86, 16]],
      [[-37, 20], [-34, 24], [-27, 23], [-20, 28], [-13, 31], [-8, 27], [-10, 20], [-16, 16], [-21, 10], [-20, 5], [-25, -2], [-29, -5], [-31, 2], [-36, 7]],
      [[-45, 1], [-41, 3], [-37, 1], [-39, -2], [-44, -2]],
      [[-50, 46], [-44, 50], [-37, 49], [-35, 43], [-39, 36], [-46, 40]],
      [[-1, 40], [5, 42], [8, 38], [4, 35], [0, 36]],
      [[43, 41], [51, 41], [56, 33], [51, 28], [46, 33]],
      [[45, 5], [49, 10], [53, 4], [58, -1], [62, -10], [61, -22], [57, -34], [50, -41], [40, -45], [31, -44], [23, -42], [17, -37], [16, -29], [18, -20], [20, -12], [24, -6], [28, -2], [31, -4], [29, -11], [29, -18], [32, -24], [37, -17], [41, -10], [45, -4]],
    ],
    high: [[4, 12, 21, 13], [-55, -7, 14, 7], [37, 16, 7, 6], [-6, 2, 12, 8]],
    green: [[-54, 32, 24, 13], [-2, -20, 20, 16], [18, 34, 18, 10], [-30, -22, 16, 12]],
    marks: { "Dohm's Complex": [-71, 1], "Burchard's Main": [-65, -1], "Covalex Complex U3ON17": [-71, -5], "Spooner's Operations": [-70, -6], "Shubin Hub MGB-229": [-93, -24], "Covalex Hub G70D04": [-88, -28], "Rayari Fakier Complex": [-82, -27], "Covalex Center W9IG05": [-83, -32], "Nam's Hub": [-65, 33], "Martucci's Main": [-23, 34] },
  },
};
const TAU = 2 * Math.PI, rad = (d) => (d * Math.PI) / 180;
const wrap = (a) => a - TAU * Math.round(a / TAU);
const key = (name) => Object.keys(PLANETS).find((n) => n.toLowerCase() === String(name ?? "").trim().toLowerCase());
export const hasGuess = (name) => !!key(name);
/** The share of the planet the outlines cover, 0 to 1. */
export const guessShare = (name) => { const p = PLANETS[key(name)]; return p ? (p.known[1] - p.known[0]) / 360 : 0; };

const W = 512, H = 256, FAR = 12, pictures = new Map();
/** The outlines as a picture, all around the planet, north up: red is how far out on the water a place is (half: the
 *  coast; 0 and 255: FAR degrees and more), green the highlands, blue the green lowlands, and how sure in alpha. */
export function guessPicture(name) {
  const k = key(name);
  if (!k) return null;
  if (pictures.has(k)) return pictures.get(k);
  const p = PLANETS[k], data = new Uint8Array(W * H * 4), smooth = (a, b, x) => { const t = Math.max(0, Math.min(1, (x - a) / (b - a))); return t * t * (3 - 2 * t); };
  const boxes = p.seas.map((s) => [Math.min(...s.map((q) => q[0])), Math.max(...s.map((q) => q[0])), Math.min(...s.map((q) => q[1])), Math.max(...s.map((q) => q[1]))]);
  for (let j = 0; j < H; j++) {
    const lat = 90 - ((j + 0.5) / H) * 180, flat = Math.max(0.2, Math.cos(rad(lat)));
    for (let i = 0; i < W; i++) {
      const lon = ((i + 0.5) / W) * 360 - 180, sure = smooth(p.known[0] - 10, p.known[0] + 10, lon) * smooth(p.known[1] + 12, p.known[1] - 8, lon) * smooth(72, 46, Math.abs(lat));
      if (sure <= 0) continue;
      let near = -FAR;
      p.seas.forEach((s, n) => {
        const b = boxes[n];
        if (lon < b[0] - FAR / flat || lon > b[1] + FAR / flat || lat < b[2] - FAR || lat > b[3] + FAR) return;
        let inside = false, d = 1e9;
        for (let a = 0, z = s.length - 1; a < s.length; z = a++) {
          const [x1, y1] = s[z], [x2, y2] = s[a];
          if (y1 > lat !== y2 > lat && lon < ((x2 - x1) * (lat - y1)) / (y2 - y1) + x1) inside = !inside;
          const dx = (x2 - x1) * flat, dy = y2 - y1, px = (lon - x1) * flat, py = lat - y1, t = Math.max(0, Math.min(1, (px * dx + py * dy) / (dx * dx + dy * dy)));
          d = Math.min(d, Math.hypot(px - t * dx, py - t * dy));
        }
        near = Math.max(near, inside ? d : -d);
      });
      const blob = (list) => Math.min(1, list.reduce((m, [x, y, w, h]) => m + Math.exp(-1.4 * (((lon - x) / w) ** 2 + ((lat - y) / h) ** 2)), 0));
      data.set([Math.max(0, Math.min(255, 127.5 + (near / FAR) * 127.5)), 255 * blob(p.high), 255 * blob(p.green), 255 * sure], (j * W + i) * 4);
    }
  }
  const made = { data, W, H };
  pictures.set(k, made);
  return made;
}

// ---- how it lies on the player's own map. Its longitudes count from wherever the planet was calibrated, so the
// estimate is turned until known outposts meet the player's spots of that name, or by hand.
const STORE = "scdash.map.guess";
const all = () => { try { return JSON.parse(localStorage.getItem(STORE)) ?? {}; } catch { return {}; } };
const plain = (s) => String(s ?? "").toLowerCase().replace(/&#0?39;|&apos;|[’`´]/g, "'").replace(/[^a-z0-9']+/g, " ").trim();
/** The player's choices: { off, turn (radians, by hand), spin: the calibration it was set with }. */
export function setGuess(name, change) {
  const k = key(name), a = all();
  a[k] = { ...a[k], ...change };
  localStorage.setItem(STORE, JSON.stringify(a));
}
/** How the estimate lies now, or null without one: { on, turn, by: "hand" | "places" | "", places }. `points`: the
 *  spots on the map ({ full, pos }); `flip`: [east, north], -1 where the map runs the other way; `spin`: the
 *  planet's calibration ({ omega, t_ref_ms }), a new one moves all longitudes. */
export function guessFor(name, points = [], flip = [1, 1], spin = null) {
  const k = key(name);
  if (!k) return null;
  const mine = all()[k] ?? {}, on = !mine.off;
  if (typeof mine.turn === "number") {
    const s = mine.spin, moved = s && spin && s.t !== spin.t_ref_ms ? (spin.omega * (spin.t_ref_ms - s.t)) / 1000 : 0;
    return { on, turn: wrap(mine.turn + flip[0] * moved), by: "hand", places: [] };
  }
  const marks = Object.entries(PLANETS[k].marks).map(([n, at]) => [plain(n), n, at]), found = [];
  for (const p of points) {
    const n = plain(p.full), m = n && marks.find(([w]) => n.includes(w));
    if (m && !found.some((f) => f.name === m[1])) found.push({ name: m[1], turn: flip[0] * latLon(p.pos).lon - rad(m[2][0]) });
  }
  const x = found.reduce((s, f) => s + Math.cos(f.turn), 0), y = found.reduce((s, f) => s + Math.sin(f.turn), 0);
  return { on, turn: found.length ? Math.atan2(y, x) : 0, by: found.length ? "places" : "", places: found.map((f) => f.name) };
}
