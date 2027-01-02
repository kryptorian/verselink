// The player's own map of a planet: its kind, and the water painted on it, which heights can't tell from flat
// ground. All colours and shapes are ours; what is where, only the player says.
import { fromLatLon } from "./globe.js";

/** What the player paints: name and colour. Older versions also had grass, forests, sand and so on: those
 *  dabs stay in the file and in friends' maps, and here they are land, as rubbed out. */
export const GROUND = { water: ["Water", "#2676b8"] };
/** Drawn by the app, not painted. */
const CAVE = { cave: "#0c0b10", "cave-rim": "#8a7660" };
/** Kinds of planet: name, colours of the low, the high and the highest ground (null: the planet's own
 *  colour); sea: how much of it is water; caps: ice at the poles from this latitude (sine); bands,
 *  glow, lights: clouds of a gas giant, cracks of lava, streets. */
export const WORLDS = {
  rock: { label: "Rocky", low: "#3d3a3a", high: "#94857a", top: "#c9beb2" },
  desert: { label: "Desert", low: "#7d5430", high: "#cfa062", top: "#efd6a4" },
  ice: { label: "Ice and snow", low: "#5d7f9a", high: "#c3dbe8", top: "#ffffff" },
  ocean: { label: "Ocean", low: "#5c7a48", high: "#9ba76a", top: "#d9d2b4", sea: 0.6, caps: 0.93 },
  green: { label: "Green", low: "#3d5f38", high: "#7f9a55", top: "#cfc7a2", sea: 0.42, caps: 0.9 },
  lava: { label: "Volcanic", low: "#1f1919", high: "#4b3b37", top: "#7d6a62", glow: 1 },
  gas: { label: "Gas giant", low: "#b27a55", high: "#eec39a", top: "#fff0dc", bands: 1 },
  city: { label: "City", low: "#34363c", high: "#7b7570", top: "#b9aca0", lights: 1 },
  barren: { label: "Barren", low: "#45484d", high: "#8f9398", top: "#c8ccd0" },
};
/** What a planet looks like until the player picks something else. */
const USUAL = {
  Hurston: "desert", Crusader: "gas", ArcCorp: "city", microTech: "ice", Daymar: "desert", Cellin: "barren", Yela: "ice", Aberdeen: "rock", Arial: "rock", Magda: "rock", Ita: "barren", Lyria: "ice", Wala: "barren", Calliope: "ice", Clio: "ice", Euterpe: "ice",
  "Pyro I": "rock", Monox: "desert", Bloom: "rock", "Pyro IV": "rock", "Pyro V": "gas", Terminus: "rock", Ignis: "lava",
};
export const worldOf = (name, picked) => (WORLDS[picked] ? picked : USUAL[name] ?? "");

const DAB = 128, soft = new Map();
function sprite(colour) {
  let s = soft.get(colour);
  if (s) return s;
  s = document.createElement("canvas");
  s.width = s.height = DAB;
  const c = s.getContext("2d"), g = c.createRadialGradient(DAB / 2, DAB / 2, 0, DAB / 2, DAB / 2, DAB / 2);
  g.addColorStop(0, colour); g.addColorStop(0.7, colour); g.addColorStop(1, `${colour}00`);
  c.fillStyle = g; c.fillRect(0, 0, DAB, DAB);
  soft.set(colour, s);
  return s;
}
/** The water's edge: a dab "shore85" or "aim85" has its middle on it and the water 85 degrees from north, land
 *  on the other side (nav/paint.rs). Several make one coast that runs through all of them. */
const shoreWay = (kind) => { const m = /^(?:shore|aim)(\d+)/.exec(kind); return m ? (m[1] * Math.PI) / 180 : null; };
export const isLand = (d) => d[3] === "land";
export const isWater = (d) => d[3] === "water" || shoreWay(d[3]) != null;
/** Painted ground with the places a ship stood on (heights.rs: `dry`): land under what the player painted, and right
 *  there over it, but not at a beach, which says it better. `bare`: measured hills that stand out of painted water. */
export function withDry(dabs, known, metres) {
  const dry = known?.dry ?? [], bare = (known?.bare ?? []).map((b) => [...b, "land"]);
  if (!dry.length) return bare.length ? [...dabs, ...bare] : dabs;
  const beach = dabs.filter((d) => shoreWay(d[3]) != null), free = ([a, o]) => !beach.some((b) => Math.hypot(a - b[0], Math.sin((o - b[1]) / 2) * 2 * Math.cos(a)) < 500 / metres);
  return [...dry.map(([a, o, r]) => [a, o, r, "land"]), ...dabs, ...dry.filter(free).map(([a, o]) => [a, o, 150 / metres, "land"]), ...bare];
}
/** How far a place is out on the water, in radians; negative on land. */
function outAt(shores, lat, lon) {
  let sum = 0, all = 0;
  for (const [a, o, r, kind] of shores) {
    const x = Math.atan2(Math.sin(lon - o), Math.cos(lon - o)) * Math.cos(a), y = lat - a, d = x * x + y * y, b = shoreWay(kind), w = 1 / (d + (r * 0.02) ** 2) ** 2;
    sum += w * (x * Math.sin(b) + y * Math.cos(b)); all += w;
  }
  return all ? sum / all : 0;
}
/** What the shader of sphere.js takes for land: no water there, and nothing to see. Differs from the water in red alone. */
const LAND = [255, 118, 184], WATER = [38, 118, 184], EDGE = 160, COARSE = 32, coasts = new Map();
/** A dab with the water's edge as a picture, north up. `high(lat, lon)`: that place is measured well over the sea. */
function coastArt(d, shores, high, key) {
  const k = `${d.join()}|${shores.map((s) => s.join()).join("|")}|${key}`;
  let s = coasts.get(k);
  if (s) return s;
  if (coasts.size > 60) coasts.clear();
  s = document.createElement("canvas"); s.width = s.height = EDGE;
  const c = s.getContext("2d"), img = c.createImageData(EDGE, EDGE), [a, o, r] = d, at = (u, v) => [a + v * r, o + (u * r) / Math.max(0.05, Math.cos(a))];
  const over = []; // hills and islands, on a coarser net: every point asks all heights around
  for (let j = 0; j < COARSE; j++) for (let i = 0; i < COARSE; i++) over.push(high?.(...at(((i + 0.5) / COARSE) * 2 - 1, 1 - ((j + 0.5) / COARSE) * 2)) ? 1 : 0);
  for (let j = 0; j < EDGE; j++) for (let i = 0; i < EDGE; i++) {
    const u = ((i + 0.5) / EDGE) * 2 - 1, v = 1 - ((j + 0.5) / EDGE) * 2, l = Math.hypot(u, v);
    if (l >= 1) continue;
    const out = Math.max(0, Math.min(1, (outAt(shores, ...at(u, v)) / r) * (EDGE / 2) + 0.5));
    const wet = over[Math.floor((j / EDGE) * COARSE) * COARSE + Math.floor((i / EDGE) * COARSE)] ? 0 : out;
    img.data.set([LAND[0] + (WATER[0] - LAND[0]) * wet, WATER[1], WATER[2], 255 * Math.min(1, (1 - l) / (0.3 - 0.15 * wet))], (j * EDGE + i) * 4);
  }
  c.putImageData(img, 0, 0); coasts.set(k, s);
  return s;
}
/** Draws dabs [lat, lon, radius, ground] on `c` (W x H); `piece([lat, lon, radius])`: where that lies
 *  on the map ({ x, y, rx, ry, turn }, null behind the planet). Later ones lie on top. `coast`: for the water's
 *  edge, { axes(dab): where it lies with its ways east and north, high (coastArt), key: which heights }. */
export function drawGround(c, W, H, dabs, piece, coast = null) {
  c.globalCompositeOperation = "source-over";
  c.clearRect(0, 0, W, H);
  let any = false;
  const shores = coast ? dabs.filter((d) => shoreWay(d[3]) != null) : [];
  for (const d of dabs) {
    const p = piece(d);
    if (!p) continue;
    const big = Math.max(p.rx, p.ry);
    if (big < 0.3 || p.x < -big || p.y < -big || p.x > W + big || p.y > H + big) continue;
    if (shoreWay(d[3]) != null) {
      const q = coast?.axes(d);
      if (!q) continue;
      any = true;
      c.globalCompositeOperation = "source-over"; c.save(); c.transform(q.east.x, q.east.y, -q.north.x, -q.north.y, q.x, q.y);
      c.drawImage(coastArt(d, shores.filter((s) => Math.hypot(s[0] - d[0], Math.sin((s[1] - d[1]) / 2) * 2 * Math.cos(d[0])) < s[2] + d[2]), coast.high, coast.key), -1, -1, 2, 2);
      c.restore();
      continue;
    }
    const colour = d[3] === "land" ? (coast ? "#ff76b8" : null) : GROUND[d[3]]?.[1] ?? CAVE[d[3]];
    if (colour) any = true;
    c.globalCompositeOperation = colour ? "source-over" : "destination-out";
    // The map lies wholly inside it.
    if (p.rx * 0.68 > Math.hypot(Math.abs(p.x - W / 2) + W / 2, Math.abs(p.y - H / 2) + H / 2)) { c.fillStyle = colour ?? "#000"; c.fillRect(0, 0, W, H); continue; }
    c.save(); c.translate(p.x, p.y); c.rotate(p.turn ?? 0);
    c.drawImage(sprite(colour ?? "#000000"), -p.rx, -p.ry, 2 * p.rx, 2 * p.ry);
    c.restore();
  }
  return any;
}

/** What the player says a place is, by the top dab there: "water", "land", "edge" (of the water) or "". */
export function groundAt(dabs, { lat, lon }) {
  for (let i = dabs.length - 1; i >= 0; i--) {
    const [a, o, r, kind] = dabs[i], x = Math.sin((lat - a) / 2) ** 2 + Math.cos(lat) * Math.cos(a) * Math.sin((lon - o) / 2) ** 2;
    if (2 * Math.asin(Math.min(1, Math.sqrt(x))) < r * 0.85) {
      if (shoreWay(kind) == null) return kind === "water" || kind === "land" ? kind : "";
      const out = outAt(dabs.filter((d) => shoreWay(d[3]) != null && Math.hypot(d[0] - a, Math.sin((d[1] - o) / 2) * 2 * Math.cos(a)) < r + d[2]), lat, lon);
      return Math.abs(out) < r * 0.02 ? "edge" : out > 0 ? "water" : "land";
    }
  }
  return "";
}

/** The place `d` radians from `p` ({ lat, lon }) towards `bearing` (radians from north, clockwise). */
export function step(p, bearing, d) {
  const lat = Math.asin(Math.max(-1, Math.min(1, Math.sin(p.lat) * Math.cos(d) + Math.cos(p.lat) * Math.sin(d) * Math.cos(bearing))));
  return { lat, lon: p.lon + Math.atan2(Math.sin(bearing) * Math.sin(d) * Math.cos(p.lat), Math.cos(d) - Math.sin(p.lat) * Math.sin(lat)) };
}
/** Always the same coast for the same place. */
const coast = (p) => { let s = (Math.abs(Math.round((p.lat * 7919 + p.lon * 104729) * 1e6)) % 2147483646) + 1; return () => (s = (s * 16807) % 2147483647) / 2147483647; };
const dab = (p, r, kind) => [p.lat, p.lon, r, kind];
const land = (pieces) => pieces.map(([p, r]) => dab(p, r, ""));

/** An island: water all around within `r`, land in the middle with an uneven coast. */
export function island(p, r) {
  const rnd = coast(p), pieces = [[p, r * 0.36]];
  for (let i = 0; i < 7; i++) pieces.push([step(p, ((i + rnd() * 0.7) / 7) * 6.283, r * (0.2 + rnd() * 0.17)), r * (0.13 + rnd() * 0.13)]);
  return [dab(p, r, "water"), ...land(pieces)];
}
/** A peninsula: land from its `tip` to the mainland at `base`, water around the tip and along both sides. */
export function peninsula(tip, base, r) {
  const A = fromLatLon({ ...tip, r: 1 }), B = fromLatLon({ ...base, r: 1 }), long = 2 * Math.asin(Math.min(1, Math.hypot(A.x - B.x, A.y - B.y, A.z - B.z) / 2));
  const y = Math.sin(base.lon - tip.lon) * Math.cos(base.lat), x = Math.cos(tip.lat) * Math.sin(base.lat) - Math.sin(tip.lat) * Math.cos(base.lat) * Math.cos(base.lon - tip.lon);
  const way = Math.atan2(y, x), all = Math.max(long, r * 1.6), rnd = coast(tip), sea = [], pieces = [], n = Math.min(60, Math.ceil(all / (r * 0.28)));
  for (let i = 0; i <= n; i++) {
    const t = i / n, p = step(tip, way, all * t);
    if (t <= 0.8) sea.push(dab(p, r, "water"));
    pieces.push([step(p, way + Math.PI / 2, (rnd() - 0.5) * r * 0.22), r * (0.26 + 0.2 * t + rnd() * 0.08)]);
  }
  return [...sea, ...land(pieces)];
}
