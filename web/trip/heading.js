// Which way you're heading on the map of space: an arrow from you that stays the same size however far
// you zoom out, with light running along it, in the colour of how well it leads to your waypoint.
// The game gives no direction there. It is your line between two /showlocation, or a quantum trip's;
// once you turned off it (sky.js), the arrow stays as your last known direction, grey and still.
import { n1 } from "./chartkit.js";

export const REACH = 106; // the course line writes its times beyond this
const BACK = 15, LONG = 100; // pixels from you to where the arrow begins and ends
const ON = 10, OFF = 45; // degrees off the way to the waypoint: up to ON is right, from OFF on wrong
const LAP = 1500; // milliseconds the light takes along the arrow (map.css)
const deg = (r) => (r * 180) / Math.PI;

/**
 * Where you're heading in the view of the map `v`, or null: { way (star-system directions), sure (you're on
 * it now), rough }, and with somewhere to go { off (degrees), goal (its name), pos, state: "good" | "near" | "bad" }.
 */
export function headingOf(v, sky, tgt) {
  if (!v.you) return null;
  if (v.qt?.way) return { way: v.qt.way, sure: true, off: 0, goal: v.qt.name, pos: v.qt.to, state: "good", quantum: true };
  const way = sky?.way ?? v.headed ?? sky?.came;
  if (!way) return null;
  if (!sky?.way) return { way, sure: false };
  const h = { way, sure: true, rough: sky.rough };
  if (!tgt) return h;
  const d = ["x", "y", "z"].map((k) => (tgt.pos[k] ?? 0) - (v.you[k] ?? 0)), l = Math.hypot(...d);
  if (l < 1) return h;
  const off = deg(Math.acos(Math.max(-1, Math.min(1, (d[0] * way.x + d[1] * way.y + d[2] * way.z) / l))));
  return { ...h, off, goal: tgt.full, pos: tgt.pos, state: off <= ON ? "good" : off < OFF ? "near" : "bad" };
}

/** Behind "You" on the map. */
export function headingWords(h) {
  if (!h) return "";
  if (!h.sure) return " · last known direction";
  if (h.quantum) return " · in quantum";
  if (h.off == null) return "";
  return h.state === "good" ? " · on course" : ` · ${h.rough ? "about " : ""}${Math.round(h.off)}° off course`;
}

/** The arrow on the map from `me`: `to(way)` turns a direction the way the map is looked at, `at` is where the
 *  goal stands there. Gives { svg, boxes }: the boxes keep names off it. */
export function headingArrow(h, me, to, at) {
  const q = h && to(h.way), flat = q ? Math.hypot(q.x, q.y) : 0;
  if (flat < 0.08) return { svg: "", boxes: [] }; // straight up or down from here
  const a = Math.atan2(q.x, q.y), x = Math.sin(a), y = -Math.cos(a);
  const boxes = [0.3, 0.6, 0.95].map((p) => { const X = me.x + x * LONG * p, Y = me.y + y * LONG * p; return [X - 15, Y - 15, X + 15, Y + 15]; });
  // The way to turn: from the arrow round to where the goal is.
  let arc = "";
  const b = at && h.state !== "good" && h.off != null ? Math.atan2(at.x - me.x, me.y - at.y) : null;
  const by = b == null ? 0 : Math.atan2(Math.sin(b - a), Math.cos(b - a));
  if (Math.abs(by) > 0.2) {
    const R = 66, s = Math.sign(by), p = (t, r = R) => `${n1(me.x + Math.sin(t) * r)} ${n1(me.y - Math.cos(t) * r)}`, end = b - s * 0.15;
    arc = `<path d="M${p(a + s * 0.12)}A${R} ${R} 0 0 ${s > 0 ? 1 : 0} ${p(end)}" class="hd-arc"/><path d="M${p(end, R - 6)}L${p(b)}L${p(end, R + 6)}Z" class="hd-tip"/>`;
  }
  // The map is drawn anew while you fly: the light goes on from where it was.
  const now = performance.now() % LAP;
  const run = h.sure ? [0, 1, 2].map((i) => `<path d="M-9 0L0 -9.5L9 0" class="hd-run" style="animation-delay:${Math.round(-now - (i * LAP) / 3)}ms"/>`).join("") : "";
  const what = !h.sure ? "Your last known direction. Fly straight and type /showlocation twice, about 10 seconds apart" : h.off == null || h.quantum ? "Where you're heading" : `${Math.round(h.off)}° off the way to ${h.goal}`;
  return {
    boxes,
    svg: `<g class="hd ${h.sure ? h.state ?? "free" : "old"}"><title>${what}</title>${arc}<g transform="translate(${n1(me.x)} ${n1(me.y)}) rotate(${n1(deg(a))})"><path d="M0 ${-BACK}V${-(LONG - 16)}" class="hd-line"/>${run}<path d="M0 ${-LONG}L13.5 ${-(LONG - 26)}L0 ${-(LONG - 19)}L-13.5 ${-(LONG - 26)}Z" class="hd-head"/></g></g>`,
  };
}
