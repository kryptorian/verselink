// Where the weapons sit on our drawings. The game reports each weapon's name and state, but not its
// place. The place comes from the ship's standard fit (loadouts.js): the area of the real ship the
// hardpoint is on (nose, wing, top turret...), moved to the same area of our own drawing.
import { FLAT } from "./flat.js";
import { classify } from "../weapons.js";

const GUN_LEN = { snub: 18, fighter: 30, mediumfighter: 30, heavyfighter: 28, gunship: 26, bomber: 24, subcapital: 14, capital: 12, bike: 20, suit: 22, rover: 20, tank: 22 };
const TURRET_R = { snub: 5, fighter: 6, mediumfighter: 6, subcapital: 6, capital: 5, bike: 5, suit: 6, tank: 9 };

/** Reads "g.wing2 g.nose1 m.wing4 t.top2 r.tail2": g guns, u tools (mining, salvage, tractor) and m missile
 *  racks with how many; t manned and r remote turrets, one entry each, with how many guns it has. */
export const readFit = (text) => (text ? text.split(" ") : []).filter(Boolean).map((e) => {
  const [, kind, area, n] = /^([gmtru])\.([a-z]+)(\d*)$/.exec(e);
  return { kind, area, n: +n || (n === "0" ? 0 : 1) };
});

const cross = (polys, at, axis) => {
  const out = [];
  for (const p of polys) for (let i = 0; i < p.length - 1; i++) {
    const a = p[i], b = p[i + 1], u = a[axis], v = b[axis];
    if (u !== v && (at - u) * (at - v) <= 0) out.push(a[1 - axis] + (b[1 - axis] - a[1 - axis]) * (at - u) / (v - u));
  }
  return out;
};

function shape(group) {
  const s = FLAT[group];
  const loop = (p) => [...p, p[0]], polys = [s.o, ...(group === "tank" ? [] : s.x ?? []).map(loop)], pts = polys.flat();
  const x1 = Math.max(...pts.map((p) => p[0])), y0 = Math.min(...pts.map((p) => p[1])), y1 = Math.max(...pts.map((p) => p[1]));
  const at = (x) => { const c = cross(polys, Math.min(x, x1 * 0.985), 0); return c.length ? [Math.min(...c), Math.max(...c)] : [y0, y1]; };
  const half = (y) => Math.max(6, ...cross([s.o], y, 1));
  const edge = (p, y) => { const c = cross([p], Math.min(Math.max(y, Math.min(...p.map((q) => q[1])) + 1), Math.max(...p.map((q) => q[1])) - 1), 1); return c.length ? c : [0]; };
  return { s, x1, y0, y1, len: y1 - y0, at, half, top: (y) => Math.max(...edge(s.u, y)), low: (y) => Math.min(...edge(s.w, y)) };
}

const WING = [0.56, 0.74, 0.42, 0.88, 0.3, 0.65, 0.49, 0.81], RACK = [0.48, 0.65, 0.33, 0.8, 0.57, 0.4, 0.73, 0.25];
const spread = (n, a, b) => Array.from({ length: n }, (_, i) => (n === 1 ? (a + b) / 2 : a + ((b - a) * i) / (n - 1)));

/** Turns a list of { kind: gun|rack|tool|turret, area, n, ref } into marks with places on the drawing. */
export function place(group, items) {
  const h = shape(group), { s, x1, y0, y1, len } = h, L = GUN_LEN[group] ?? 22, R = TURRET_R[group] ?? 8;
  const marks = [], add = (it, o) => marks.push({ id: marks.length, kind: it.kind, n: it.n ?? 1, ref: it.ref, l: it.kind === "rack" ? L * 0.62 : L * (it.kind === "tool" ? 0.8 : 1), r: it.you ? Math.max(R * 1.4, 8) : R, you: !!it.you, turn: 0, face: "both", ...o });
  const by = new Map();
  const ground = group === "tank" || group === "rover"; // launchers on vehicles sit on the roof, not under the floor
  for (const raw of items) { const it = ground && raw.kind === "rack" ? { ...raw, area: "top" } : raw, k = `${it.kind === "turret" ? "t" : it.kind === "rack" ? "m" : "g"}.${it.area}`; if (!by.has(k)) by.set(k, []); by.get(k).push(it); }
  const mid = (y) => (group === "sail" ? 0 : (h.top(y) + h.low(y)) / 2);
  let sideRow = 0;
  for (const [key, list] of by) {
    const [t, area] = key.split(".");
    if (t === "t") {
      const n = list.length;
      if (area === "top" || area === "bottom") {
        const own = (area === "top" ? s.t : s.bt) ?? [], c = area === "top" ? Math.max(...s.c.map((p) => p[1])) + R + 3 : y0 + len * 0.3;
        // Our own turret spots first, front to back, then even steps along the middle.
        const spots = own.filter((p) => !p[0]).length >= n ? own.filter((p) => !p[0]).slice(0, n).map((p) => p[1]) : spread(n, n === 1 ? c + 6 : Math.min(c, y0 + len * 0.55), n === 1 ? c + 6 : y0 + len * 0.82);
        const lanes = n > 6 ? 2 : 1, ys = lanes === 1 ? spots : spread(Math.ceil(n / 2), y0 + len * 0.25, y0 + len * 0.85);
        list.forEach((it, i) => { const y = ys[lanes === 1 ? i : i >> 1], x = lanes === 1 || (n % 2 && i === n - 1) ? 0 : (i % 2 ? 1 : -1) * Math.min(h.half(y) * 0.55, 20); add(it, { x, y, z: area === "top" ? h.top(y) - 0.5 : h.low(y) + 0.5, face: area, pair: !!x, turn: n > 1 && i === n - 1 && y > y0 + len * 0.7 ? 180 : 0 }); });
      } else if (area === "tail" || area === "nose" || area === "chin") {
        list.forEach((it, i) => { const off = i - (n - 1) / 2, back = area === "tail", y = back ? y1 - R * 1.1 : h.at(0)[0] + R * 1.4 + (area === "chin" ? 4 : 0); add(it, { x: off * R * 2.6, y, z: area === "chin" ? h.low(y + 6) : mid(y), face: area === "chin" ? "bottom" : "both", turn: back ? 180 : 0, pair: !!off }); });
      } else {
        // Side turrets: "left" and "right", or "side" for one on each side in turn.
        const L1 = list.filter((it, i) => (area === "side" ? i % 2 === 0 : area === "left")), R1 = list.filter((it) => !L1.includes(it));
        const same = (area === "side" ? R1.length : (by.get(area === "left" ? "t.right" : "t.left") ?? []).length);
        for (const [row, sg] of [[L1, -1], [R1, 1]]) row.forEach((it, i) => { const y = spread(row.length, y0 + len * (row.length > 1 ? 0.32 : 0.5), y0 + len * (row.length > 1 ? 0.76 : 0.5))[i]; add(it, { x: sg * (h.half(y) - R * 0.3), y, z: mid(y), turn: sg * 90, pair: i < (area === "side" ? (sg < 0 ? R1 : L1).length : same) }); });
      }
      continue;
    }
    // Guns, racks and tools: an odd one goes in the middle, the rest in left and right pairs.
    const rack = t === "m", n = list.length, flat = ["nose", "chin", "top", "bottom", "body", "tail", "left", "right"].includes(area), pods = s.g ?? [];
    let i = 0;
    const face = area === "top" ? "top" : rack || area === "chin" || area === "bottom" ? "bottom" : "both";
    const lift = (y, wing) => (face === "bottom" && !wing ? h.low(y) - (rack ? 0.5 : 0) : face === "top" ? h.top(y) : area === "nose" ? mid(y) : (s.sg?.[0]?.[0] ?? 0) - (rack ? 9 : 0));
    const yAt = (x, k) => {
      if (rack) { const [a, b] = area === "nose" ? [y0, y0 + len * 0.3] : area === "body" || area === "bottom" ? [y0 + len * 0.35, y0 + len * 0.85] : h.at(x); return a + (b - a) * (area === "body" || area === "bottom" ? 0.35 + 0.35 * (k >> 1) : 0.5); }
      if (area === "top" || area === "bottom") return y0 + len * 0.45;
      if (area === "body") return y0 + len * (0.42 + 0.1 * (k >> 1));
      if (area === "tail") return y1 - L * 0.3;
      return h.at(x)[0] + L * (area === "chin" ? 0.45 : 0.28);
    };
    if (n % 2) { const it = list[i++], y = area === "left" || area === "right" ? y0 + len * 0.42 : yAt(0, 0), x = area === "left" ? 1 - h.half(y) : area === "right" ? h.half(y) - 1 : 0; add(it, { x, y, z: lift(y, false), face, turn: area === "tail" ? 180 : 0 }); }
    for (let k = 0; i < n; k++) {
      const step = rack ? 7 : 5.4;
      let x, y;
      if (!flat && !rack && area !== "tip" && pods[k]) [x, y] = pods[k];
      else {
        x = area === "tip" ? x1 * 0.97 - k * step : area === "body" && !rack ? h.half(yAt(0, k)) - 1 : flat ? (n % 2 ? step : step * 0.6) + k * step : x1 * (rack ? RACK : WING)[k % 8] * (1 - 0.06 * Math.floor(k / 8));
        y = yAt(x, k);
      }
      const z = lift(y, !flat) - (flat && area !== "body" ? 0 : (sideRow++ % 3) * 4);
      const pair = i + 1 < n;
      add(list[i++], { x: -x, y, z, face, pair, turn: area === "tail" ? 180 : 0 });
      if (i < n) add(list[i++], { x, y, z, face, pair: true, turn: area === "tail" ? 180 : 0 });
    }
  }
  // A tank's top turret with one gun is the long barrel that belongs to the drawing.
  if (group === "tank") { const m = marks.find((x) => x.kind === "turret" && x.n === 1 && x.face === "top"); if (m) { m.barrel = true; m.y = 40; m.face = "both"; } }
  // Nothing sits on top of something else: the later one moves along the ship, away from the ends.
  const w = (m) => (m.kind === "turret" ? m.r : 2.4), tall = (m) => (m.kind === "turret" ? m.r * 1.1 : m.l * 0.42);
  const hit = (a, b) => (a.face === b.face || a.face === "both" || b.face === "both") && Math.abs(a.x - b.x) < w(a) + w(b) && Math.abs(a.y - b.y) < tall(a) + tall(b);
  marks.forEach((m, i) => {
    const start = m.y, dir = start > (y0 + y1) / 2 ? -1 : 1;
    for (let k = 1; k < 40 && marks.slice(0, i).some((o) => hit(m, o)); k++) m.y = start + dir * k * 2.5;
    if (m.y !== start && m.face !== "both") m.z += m.face === "top" ? h.top(m.y) - h.top(start) : h.low(m.y) - h.low(start);
  });
  return marks;
}

/** The standard fit as drawable items. */
export const fitItems = (fit, extra = {}) => fit.flatMap((e) => (e.kind === "t" || e.kind === "r"
  ? [{ kind: "turret", area: e.area, n: e.n, remote: e.kind === "r", ...extra }]
  : Array.from({ length: e.n }, () => ({ kind: { g: "gun", m: "rack", u: "tool" }[e.kind], area: e.area, ...extra }))));

// Identical weapons sit left and right; the odd ones go in the middle.
function pairsFirst(list) {
  const names = new Map(), pairs = [], odd = [];
  for (const x of list) { if (!names.has(x.w.name)) names.set(x.w.name, []); names.get(x.w.name).push(x); }
  for (const g of names.values()) { const n = g.length - (g.length % 2); pairs.push(...g.slice(0, n)); odd.push(...g.slice(n)); }
  return [...pairs, ...odd];
}
// The areas of one kind, those with a pair first.
const areasOf = (fit, kind) => {
  const pairs = [], odd = [];
  for (const e of fit) if (e.kind === kind) { for (let i = 0; i < e.n - (e.n % 2); i++) pairs.push(e.area); if (e.n % 2) odd.push(e.area); }
  return [...pairs, ...odd];
};
const SEAT_AREA = [["top", /top|upper|dorsal/i], ["bottom", /bottom|lower|belly|ventral|ball/i], ["left", /left|port/i], ["right", /right|starboard/i], ["tail", /rear|tail|aft|back/i], ["nose", /nose|front|fore/i]];

/** The turret of the standard fit that the player most likely sits in, by the seat's name, the
 *  number of guns and whether it is manned. sure: the best ones are all on that part of the ship. */
export function seatTurret(fit, guns, seatName = "", manned = true) {
  const ts = fit.filter((e) => e.kind === "t" || e.kind === "r"), want = SEAT_AREA.filter(([, re]) => re.test(seatName)).map(([a]) => a);
  const score = (e) => (want.includes(e.area) || (e.area === "chin" && want.includes("nose")) ? 8 : e.area === "side" && (want.includes("left") || want.includes("right")) ? 6 : 0) + (guns && e.n === guns ? 3 : 0) + (manned === (e.kind === "t") ? 2 : 0);
  const rated = ts.map((e) => [score(e), e]).sort((a, b) => b[0] - a[0]);
  return { mine: rated[0]?.[1] ?? null, sure: rated.length > 0 && rated.every(([n, e]) => n < rated[0][0] || e.area === rated[0][1].area) };
}

/** What to draw for the ship the player is in. The game's count always wins over the standard fit.
 *  Each item's ref lists the reported weapons it stands for; an item with no ref is a turret or gun
 *  the game did not report for this seat, from the standard fit. In a turret seat only the turrets
 *  are drawn, and the player's own is marked (you). */
export function liveItems(weapons, fit, { turretSeat = false, seatName = "", manned = true } = {}) {
  const all = weapons.map((w, i) => ({ w, i, c: classify(w.name) }));
  const others = (e) => fitItems([e], { ref: null });
  if (turretSeat) {
    const arms = all.filter((x) => x.c.family !== "ordnance"), rest = all.filter((x) => x.c.family === "ordnance"), named = arms.filter((x) => x.c.kind === "turret");
    const { mine, sure } = seatTurret(fit, arms.length, seatName, manned);
    // One entry that is itself called a turret doesn't tell how many guns it has.
    const known = arms.length > 0 && !(arms.length === 1 && named.length === 1);
    const theirs = fit.filter((e) => e !== mine && (e.kind === "t" || e.kind === "r")).flatMap(others);
    const you = { kind: "turret", area: mine?.area ?? "top", n: known ? arms.length : mine?.n ?? 2, ref: (arms.length ? arms : rest).map((x) => x.i), you: true, sure, counted: known ? "game" : mine ? "fit" : "" };
    // Several on one side are drawn front to back.
    return /front|fore/i.test(seatName) ? [you, ...theirs] : [...theirs, you];
  }
  if (!all.length) return fit.flatMap(others);
  const out = [], turrets = all.filter((x) => x.c.kind === "turret"), put = (list, kind, areas, spare) => list.forEach((x, i) => out.push({ kind, area: areas[i] ?? spare(i), ref: [x.i] }));
  const tools = all.filter((x) => x.c.kind === "tool"), racks = all.filter((x) => x.c.family === "ordnance"), guns = all.filter((x) => !turrets.includes(x) && !tools.includes(x) && !racks.includes(x));
  // Guns past the fixed ones are the ones in turrets the pilot fires (a nose or top turret).
  const free = areasOf(fit, "g"), ts = fit.filter((e) => e.kind === "r").concat(fit.filter((e) => e.kind === "t")), used = new Set();
  let extra = guns.length - free.length;
  const sorted = pairsFirst(guns);
  if (!turrets.length) for (const e of ts) if (e.kind === "r" && extra >= e.n && used.size < 3) { used.add(e); extra -= e.n; out.push({ kind: "turret", area: e.area, n: e.n, ref: sorted.splice(-e.n).map((x) => x.i) }); }
  const odd = sorted.length % 2;
  // Without a standard fit: an odd gun in the nose, the rest on the wings.
  put(sorted, "gun", free.length ? free : [], (i) => (!free.length && odd && i === sorted.length - 1 ? "nose" : "wing"));
  put(pairsFirst(racks), "rack", areasOf(fit, "m"), () => "wing");
  put(tools, "tool", areasOf(fit, "u"), () => "nose");
  // Kinds the game lists none of stay in the drawing, dimmed.
  const none = new Set([!tools.length && "u", !racks.length && "m", !guns.length && "g"]);
  for (const e of fit) if (none.has(e.kind)) out.push(...others(e));
  turrets.forEach((x, i) => { const e = ts[i]; if (e) used.add(e); out.push({ kind: "turret", area: e?.area ?? (i % 2 ? "bottom" : "top"), n: e?.n ?? 2, ref: [x.i] }); });
  for (const e of ts) if (!used.has(e)) out.push(...others(e));
  return out;
}

const word = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
/** "4 guns, 6 missile racks, 1 turret with 2 guns" */
export function countText(items) {
  const n = (k) => items.filter((i) => i.kind === k).length, t = items.filter((i) => i.kind === "turret"), barrels = t.reduce((s, i) => s + i.n, 0);
  return [n("gun") && word(n("gun"), "gun"), n("rack") && word(n("rack"), "missile or bomb rack"), n("tool") && word(n("tool"), "tool"), t.length && `${word(t.length, "turret")}${barrels ? ` with ${word(barrels, "gun")}${t.length > 1 ? " in total" : ""}` : ""}`].filter(Boolean).join(", ");
}
