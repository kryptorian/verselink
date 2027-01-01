// An estimate of a planet's seas and land for ground nobody has been to yet: rough outlines placed by hand, our own
// drawing. For Nyx I they follow where the continents lie on the game's star map in a player's five screenshots
// (Dec 2026), and for the far side a look at where a community map has them. About one point every 10 degrees, no
// coast is traced: the coastline, the colours and everything else is made up here and in sphere.js. No picture or
// map file of the game or of anybody else is in here.
import { latLon } from "./globe.js";

/** Longitude and latitude in degrees, longitudes from a middle of our own and on past 180 where that is easier.
 *  All is sea but the `lands`; `seas` lie in them and `isles` ([lon, lat, radius]) in the water; `high`, `green`: red
 *  highlands and green lowlands, [lon, lat, half width, half height]; `marks`: outposts by the name the game gives
 *  them, to line it up with the player's own map. */
const PLANETS = {
  "Nyx I": {
    lands: [
      // From the big western land over the narrow bridge in the north to the long one in the middle and its southern hook.
      [[-106, 38], [-101, 52], [-86, 63], [-62, 69], [-40, 65], [-24, 57], [-6, 63], [16, 68], [40, 67], [60, 64], [62, 57], [51, 53], [50, 43], [59, 37], [69, 44], [84, 46], [97, 45], [101, 53], [108, 59], [122, 54], [139, 49], [156, 40], [170, 32], [172, 20], [166, 18], [157, 31], [142, 37], [122, 37], [112, 32], [99, 29], [105, 18], [111, 7], [106, -4], [113, -12], [111, -25], [113, -40], [124, -42], [134, -33], [139, -20], [138, -5], [143, 9], [151, 10], [157, -4], [163, -20], [164, -34], [157, -48], [143, -58], [126, -68], [106, -72], [95, -64], [91, -51], [76, -43], [70, -29], [73, -14], [68, -2], [60, 6], [55, -2], [53, -16], [43, -27], [35, -24], [34, -12], [27, -13], [25, -27], [22, -42], [21, -55], [6, -65], [-18, -71], [-50, -73], [-86, -72], [-112, -68], [-135, -58], [-136, -43], [-122, -31], [-110, -20], [-108, -6], [-112, 6], [-106, 20]],
      // The round one on the far side.
      [[179, -24], [177, -10], [185, 0], [184, 12], [190, 25], [198, 39], [206, 51], [220, 50], [232, 40], [238, 24], [239, 6], [233, -11], [223, -23], [208, -32], [190, -35]],
    ],
    seas: [
      [[-101, 9], [-94, 18], [-86, 23], [-77, 23], [-71, 17], [-72, 7], [-74, -1], [-71, -10], [-79, -19], [-90, -17], [-99, -9]],
      [[-37, 24], [-28, 30], [-15, 31], [-7, 27], [-11, 18], [-19, 9], [-22, 0], [-31, -2], [-37, 9]],
      [[-46, 2], [-40, 4], [-37, 0], [-41, -3], [-45, -2]],
      [[-38, 45], [-31, 46], [-29, 39], [-35, 37]],
    ],
    isles: [[118, -14, 4], [127, -20, 3], [171, -39, 3.5], [174, 5, 2.5], [31, -32, 3], [80, 57, 3], [168, 45, 2.5], [182, -52, 3]],
    high: [[4, 11, 20, 13], [-56, -8, 19, 8], [47, 15, 9, 8], [203, 8, 16, 14], [153, -2, 6, 8], [80, -14, 7, 9]],
    green: [[-61, 43, 26, 14], [-4, -22, 20, 17], [84, 12, 11, 16], [92, -36, 14, 11], [223, 24, 12, 16], [22, 46, 20, 10], [-84, -42, 26, 9]],
    marks: { "Dohm's Complex": [-71, 1], "Burchard's Main": [-65, -1], "Covalex Complex U3ON17": [-71, -5], "Spooner's Operations": [-70, -6], "Shubin Hub MGB-229": [-93, -24], "Covalex Hub G70D04": [-88, -28], "Rayari Fakier Complex": [-82, -27], "Covalex Center W9IG05": [-83, -32], "Nam's Hub": [-65, 33], "Martucci's Main": [-23, 34], "Covalex Main Site": [64, 33], "Baltz's Main Site": [74, 30], "Rayari Embleton Hub": [67, 27], "Barraclough's Main Site": [98, 35] },
  },
};
const TAU = 2 * Math.PI, rad = (d) => (d * Math.PI) / 180;
const wrap = (a) => a - TAU * Math.round(a / TAU);
const key = (name) => Object.keys(PLANETS).find((n) => n.toLowerCase() === String(name ?? "").trim().toLowerCase());
export const hasGuess = (name) => !!key(name);
const W = 256, H = 128, FAR = 12, pictures = new Map();
/** The outlines as a picture, all around the planet, north up: red is how far out on the water a place is (half: the
 *  coast; 0 and 255: FAR degrees and more), green the highlands, blue the green lowlands, and how sure in alpha. */
export function guessPicture(name) {
  const k = key(name);
  if (!k) return null;
  if (pictures.has(k)) return pictures.get(k);
  const p = PLANETS[k], data = new Uint8Array(W * H * 4), smooth = (a, b, x) => { const t = Math.max(0, Math.min(1, (x - a) / (b - a))); return t * t * (3 - 2 * t); };
  const shape = (s) => ({ s, mid: (Math.min(...s.map((q) => q[0])) + Math.max(...s.map((q) => q[0]))) / 2, box: [Math.min(...s.map((q) => q[0])), Math.max(...s.map((q) => q[0])), Math.min(...s.map((q) => q[1])), Math.max(...s.map((q) => q[1]))] });
  const lands = p.lands.map(shape), seas = p.seas.map(shape);
  /** How far inside the nearest of these outlines a place is, in degrees; outside: below 0. */
  const within = (list, lon0, lat, flat) => list.reduce((most, { s, mid, box: b }) => {
    const lon = lon0 + 360 * Math.round((mid - lon0) / 360);
    if (lon < b[0] - FAR / flat || lon > b[1] + FAR / flat || lat < b[2] - FAR || lat > b[3] + FAR) return most;
    let inside = false, d = 1e9;
    for (let a = 0, z = s.length - 1; a < s.length; z = a++) {
      const [x1, y1] = s[z], [x2, y2] = s[a];
      if (y1 > lat !== y2 > lat && lon < ((x2 - x1) * (lat - y1)) / (y2 - y1) + x1) inside = !inside;
      const dx = (x2 - x1) * flat, dy = y2 - y1, px = (lon - x1) * flat, py = lat - y1, t = Math.max(0, Math.min(1, (px * dx + py * dy) / (dx * dx + dy * dy)));
      d = Math.min(d, Math.hypot(px - t * dx, py - t * dy));
    }
    return Math.max(most, inside ? d : -d);
  }, -FAR);
  for (let j = 0; j < H; j++) {
    const lat = 90 - ((j + 0.5) / H) * 180, flat = Math.max(0.2, Math.cos(rad(lat))), sure = smooth(86, 70, Math.abs(lat));
    if (sure <= 0) continue;
    for (let i = 0; i < W; i++) {
      const lon = ((i + 0.5) / W) * 360 - 180, off = (x) => lon - x - 360 * Math.round((lon - x) / 360);
      const isle = p.isles.reduce((m, [x, y, r]) => Math.max(m, r - Math.hypot(off(x) * flat, lat - y)), -FAR);
      const wet = Math.min(Math.max(-within(lands, lon, lat, flat), within(seas, lon, lat, flat)), -isle);
      const blob = (list) => Math.min(1, list.reduce((m, [x, y, w, h]) => m + Math.exp(-1.4 * ((off(x) / w) ** 2 + ((lat - y) / h) ** 2)), 0));
      data.set([Math.max(0, Math.min(255, 127.5 + (wet / FAR) * 127.5)), 255 * blob(p.high), 255 * blob(p.green), 255 * sure], (j * W + i) * 4);
    }
  }
  const made = { data, W, H };
  pictures.set(k, made);
  return made;
}

/** The estimate put right by what the player found: `facts` = [lat, lon, true for water, false for land] on their map.
 *  Around each the estimate gives way, up to PUT_RIGHT degrees off; what the nearest one says counts. */
const PUT_RIGHT = 4.5;
export function rightedPicture(name, facts, flip, turn) {
  const p = guessPicture(name);
  if (!p || !facts.length) return p;
  // Many heights and strokes lie in one point of the picture: there the more frequent kind counts.
  const votes = new Map(), near = new Float32Array(W * H).fill(PUT_RIGHT), wet = new Uint8Array(W * H), data = p.data.slice();
  for (const [lat, lon, water] of facts) {
    const x = (((flip[0] * lon - turn) / TAU + 0.5) % 1 + 1) % 1, i = Math.min(W - 1, Math.floor(x * W)), j = Math.min(H - 1, Math.max(0, Math.floor((0.5 - (flip[1] * lat) / Math.PI) * H)));
    votes.set(j * W + i, (votes.get(j * W + i) ?? 0) + (water ? 1 : -1));
  }
  const px = 360 / W, tall = Math.ceil(PUT_RIGHT / px);
  for (const [o, v] of votes) {
    if (!v) continue;
    const i = o % W, j = (o - i) / W, flat = Math.max(0.1, Math.cos(rad(90 - (j + 0.5) * px))), wide = Math.min(W / 2, Math.ceil(PUT_RIGHT / px / flat));
    for (let b = Math.max(0, j - tall); b <= Math.min(H - 1, j + tall); b++) for (let a = -wide; a <= wide; a++) {
      const q = b * W + ((i + a + W) % W), d = Math.hypot(a * flat, b - j) * px;
      if (d < near[q]) { near[q] = d; wet[q] = v > 0; }
    }
  }
  for (let q = 0; q < near.length; q++) if (near[q] < PUT_RIGHT) {
    const sure = ((1 - near[q] / PUT_RIGHT) * 1.5 - 0.25) * FAR, was = ((p.data[q * 4] - 127.5) / 127.5) * FAR, now = wet[q] ? Math.max(was, sure) : Math.min(was, -sure);
    data[q * 4] = Math.max(0, Math.min(255, 127.5 + (now / FAR) * 127.5));
  }
  return { data, W, H };
}
/** What the estimate (`p`, a picture) says about a place on the player's map, "water" or "land"; "" near a coast and at
 *  the poles, where it can't tell. `flip`, `turn`: how it lies (guessFor). */
export function guessAt(p, { lat, lon }, flip, turn) {
  if (!p) return "";
  const x = ((flip[0] * lon - turn) / TAU + 0.5) % 1, i = Math.floor((x < 0 ? x + 1 : x) * W) % W, j = Math.min(H - 1, Math.max(0, Math.floor((0.5 - (flip[1] * lat) / Math.PI) * H))), o = (j * W + i) * 4, out = ((p.data[o] - 127.5) / 127.5) * FAR;
  return p.data[o + 3] < 128 || Math.abs(out) < 4 ? "" : out > 0 ? "water" : "land";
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
