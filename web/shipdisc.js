// Your ship in the middle of a flat disc, seen from behind and a little above: the waypoint and the other places you
// know in space lie around it. A post up from the disc: above you; down: below you. Display only. The directions come
// from how you flew (nav/aim.rs), so they are those of the last /showlocation.
import { KIND_ICON, KIND_COLOR } from "./placekinds.js";
import { aimSvg, around } from "./spaceaim.js";

const rad = (d) => (d * Math.PI) / 180, n1 = (v) => v.toFixed(1);
const CYAN = "rgb(var(--k3fe0ff, 63, 224, 255))";
const esc = (t) => String(t ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const short = (t, n) => (t.length > n ? `${t.slice(0, n - 1)}…` : t);

// The eye: behind the ship and above it. x: right, y: ahead, z: up; the disc has radius 1.
const W = 466, MID = 208, EYE = { y: -3.2, z: 2.05 }, F = 620, tilt = Math.atan2(EYE.z, -EYE.y), ct = Math.cos(tilt), st = Math.sin(tilt);
function see(x, y, z) {
  const a = y - EYE.y, b = z - EYE.z, d = a * ct - b * st;
  return { x: W / 2 + (x / d) * F, y: MID - ((a * st + b * ct) / d) * F, d };
}
const line = (ps) => ps.map((p, i) => `${i ? "L" : "M"}${n1(p.x)} ${n1(p.y)}`).join("");
const flat = (deg, r) => see(Math.sin(rad(deg)) * r, Math.cos(rad(deg)) * r, 0);
const arc = (from, to, r, n = 40) => Array.from({ length: n + 1 }, (_, i) => flat(from + ((to - from) * i) / n, r));
const ring = (r) => `${line(arc(0, 360, r, 72).slice(0, -1))}Z`;

// You: a little triangle lying on the disc.
const SHIP = `<path d="${line([see(0, 0.1, 0), see(0.065, -0.075, 0), see(-0.065, -0.075, 0)])}Z" style="fill:rgb(var(--ke6f6ff, 230, 246, 255))" stroke="rgba(2, 8, 14, .85)" stroke-width="1.5" stroke-linejoin="round"/>`;
// What never changes: the disc, the slice in front of you and the marks every 15 degrees.
const DISC = `<path d="${ring(1.12)}" style="fill:rgba(var(--k3fe0ff, 63, 224, 255), .07);stroke:${CYAN}" stroke-opacity=".35"/>`;
const FRONT = `${line([see(0, 0, 0), ...arc(-35, 35, 1.04, 20)])}Z`;
const RINGS = `<g fill="none" style="stroke:${CYAN}"><path d="${ring(0.35)}${ring(0.7)}" stroke-opacity=".28"/><path d="${ring(1.04)}" stroke-opacity=".85" stroke-width="2"/>${Array.from({ length: 24 }, (_, i) => `<path d="${line([flat(i * 15, 1.04), flat(i * 15, i % 3 ? 1.08 : 1.12)])}" stroke-opacity=".8" stroke-width="${i % 3 ? 1.2 : 2.6}"/>`).join("")}</g>`;

// Rings that light up one after another, from the ship outwards.
const WAVE = `<g class="disc-wave" fill="none" style="stroke:${CYAN}">${Array.from({ length: 12 }, (_, i) => `<path d="${ring(0.12 + i * 0.09)}" style="--i:${i}"/>`).join("")}</g>`;

function icon(kind, x, y, size, col) {
  return `<circle cx="${n1(x)}" cy="${n1(y)}" r="${n1(size * 0.62)}" fill="rgba(4, 14, 24, .82)"/><g transform="translate(${n1(x - size / 2)} ${n1(y - size / 2)}) scale(${(size / 24).toFixed(3)})" fill="none" stroke="${col}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${KIND_ICON[kind] ?? KIND_ICON.place}</g>`;
}
/** One place on its post. `v`: unit vector { x (right), y (up), ahead }, `r`: how far out on the disc, 0..1. */
function post(v, r) {
  const foot = see(v.x * r, v.ahead * r, 0), top = see(v.x * r, v.ahead * r, v.y * r);
  return { foot, top, draw: (col, w, e) => `<ellipse cx="${n1(foot.x)}" cy="${n1(foot.y)}" rx="${e}" ry="${e / 2}" fill="${col}" fill-opacity=".25" stroke="${col}" stroke-width="${w > 3 ? 2 : 1.2}"/>${Math.abs(foot.y - top.y) > 3 ? `<path d="${line([foot, top])}" stroke="${col}" stroke-width="${w}"${v.y < 0 ? ' stroke-dasharray="7 4"' : ""}/>` : ""}` };
}

/** Unit vectors { x (right), y (up), ahead } from nose and up (as nav/aim.rs gives them) for a gap in star-system metres. */
export function seenFrom(nose, up, gap) {
  const l = Math.hypot(gap.x, gap.y, gap.z);
  if (!nose || !up || !(l > 0)) return null;
  const dot = (a) => (a.x * gap.x + a.y * gap.y + a.z * gap.z) / l;
  return { x: dot({ x: nose.y * up.z - nose.z * up.y, y: nose.z * up.x - nose.x * up.z, z: nose.x * up.y - nose.y * up.x }), y: dot(up), ahead: dot(nose) };
}

/** How far the disc can reach, in metres; 0: as far as your farthest place. */
export const RANGES = [1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 0];
export const rangeText = (r) => (!r ? "Everything" : r >= 1e9 ? `${r / 1e9} Gm` : `${(r / 1000).toLocaleString("en-US")} km`);

/** `aim`: the server's aim, `name` and `kind` of the waypoint, `places`: [{ name, kind, v (unit vector), m (metres) }],
 *  `range`: only places up to that far (metres; 0: all), `far`: writes a distance, `stale`: you turned since, `wave`: with rings for the scan (overlay.css). The waypoint is always at the edge; of the others the closer ones are further in. */
export function discSvg({ aim, name, kind, places = [], range = 0, far = null, stale = false, wave = false }) {
  const p = around(aim), on = !aim.step && aim.off < 5, back = !!p && p.ahead < 0, col = on ? "#5ff0a0" : back ? "#ff8f6b" : "#ffc45a";
  let under = "", items = [{ d: see(0, 0, 0).d, html: SHIP }], over = "", bottom = 346;
  // Boxes [x, y, w, h] that are taken: the ship and the small compass first.
  const boxes = [[W / 2 - 13, see(0, 0, 0).y - 13, 26, 26], [0, 0, 100, 100]];
  const free = (b) => !boxes.some((o) => b[0] < o[0] + o[2] && o[0] < b[0] + b[2] && b[1] < o[1] + o[3] && o[1] < b[1] + b[3]);
  const inside = (b) => b[0] >= 2 && b[0] + b[2] <= W - 2 && b[1] >= 0;
  let goal = null;
  if (p) {
    const yaw = (Math.atan2(p.x, p.ahead) * 180) / Math.PI;
    goal = post(p, 1);
    if (on) under += `<path d="${line([see(0, 0.18, 0), see(0, 0.88, 0)])}" stroke="${col}" stroke-width="3" stroke-dasharray="7 6"/>`;
    else if (Math.abs(yaw) >= 3) {
      const q = arc(0, yaw, 0.93), e = q.at(-2), h = q.at(-5);
      under += `<path d="${line(q.slice(0, -1))}" fill="none" stroke="${col}" stroke-width="5" stroke-linecap="round"/><path d="M13 0L-7 -9L-7 9Z" fill="${col}" transform="translate(${n1(e.x)} ${n1(e.y)}) rotate(${n1((Math.atan2(e.y - h.y, e.x - h.x) * 180) / Math.PI)})"/>`;
    }
    boxes.push([goal.top.x - 24, goal.top.y - 24, 48, 48]);
    bottom = Math.max(bottom, goal.top.y + 34);
    items.push({ d: goal.foot.d, html: `<g class="disc-item" style="--r:1">${goal.draw(col, 4.5, 13)}<circle cx="${n1(goal.top.x)}" cy="${n1(goal.top.y)}" r="27" fill="none" stroke="${col}" stroke-width="3" stroke-dasharray="6 4"/>${icon(kind, goal.top.x, goal.top.y, 32, "#fff")}</g>` });
  } else if (aim.step === 1) under += [0.42, 0.6, 0.78].map((r) => `<path d="${line([see(-0.1, r, 0), see(0, r + 0.1, 0), see(0.1, r, 0)])}" fill="none" stroke="#ffc45a" stroke-width="5" stroke-linecap="round" stroke-linejoin="round" opacity="${1.2 - r}"/>`).join("");
  else {
    // Pull the nose up by 45 degrees.
    const q = Array.from({ length: 21 }, (_, i) => see(0, 0.95 * Math.cos(rad(i * 2.25)), 0.95 * Math.sin(rad(i * 2.25)))), e = q.at(-1);
    over += `<path d="${line([see(0, 0.18, 0), see(0, 0.95, 0)])}" stroke="#ffc45a" stroke-width="2" stroke-dasharray="5 5"/><path d="${line(q)}" stroke="#ffc45a" stroke-width="6" fill="none"/><path d="M${n1(e.x)} ${n1(e.y - 20)}l13 22h-26z" fill="#ffc45a"/><text x="${n1(e.x + 24)}" y="${n1(e.y + 4)}" class="disc-goal" style="fill:#ffc45a">45° up</text>`;
  }
  // The other places, nearest first. One that would cover another moves in or out a little (how far out is only a
  // rough scale), and is left out if that doesn't help.
  const seen = places.filter((o) => o.v && o.m > 0 && (!range || o.m <= range)).sort((a, b) => a.m - b.m), put = [];
  const hi = Math.log10(range || (seen.at(-1)?.m ?? 1)), lo = range ? Math.max(hi - 3, Math.min(hi - 1, Math.log10(seen[0]?.m ?? 1))) : Math.log10(seen[0]?.m ?? 1);
  for (const o of seen) {
    if (put.length >= 14) break;
    const r0 = hi - lo < 0.05 ? 0.7 : Math.max(0.35, 0.45 + (0.47 * (Math.log10(o.m) - lo)) / (hi - lo));
    for (const by of [0, 0.09, -0.09, 0.18, -0.18]) {
      const t = post(o.v, Math.min(1, r0 + by)), spot = [t.top.x - 11, t.top.y - 11, 22, 22];
      if (!free(spot)) continue;
      boxes.push(spot); put.push([o, t, Math.min(1, r0 + by) * Math.hypot(o.v.x, o.v.ahead)]);
      bottom = Math.max(bottom, t.top.y + 16);
      break;
    }
  }
  if (goal) {
    // The name over it (or beside or under it), where it covers the least.
    const { x, y } = goal.top, label = `◎ ${short(name, 18)}`, w = label.length * 11;
    const at = [[Math.max(4, Math.min(W - w - 4, x - w / 2)), y - 54, w, 24], [x + 34, y - 12, w, 24], [x - 34 - w, y - 12, w, 24], [Math.max(4, Math.min(W - w - 4, x - w / 2)), y + 31, w, 24]];
    if (p.y < -0.15) at.push(at.shift()); // not on its post
    const b = at.find((q) => inside(q) && free(q)) ?? at.find(inside) ?? at[0];
    boxes.push(b);
    bottom = Math.max(bottom, b[1] + 30);
    over += `<text x="${n1(b[0] + w / 2)}" y="${n1(b[1] + 18)}" text-anchor="middle" class="disc-goal">${esc(label)}</text>`;
  }
  for (const [o, t, out] of put) {
    const text = short(o.name, 14), w = text.length * 8.4, c = KIND_COLOR[o.kind] ?? "#9cc4d8", right = [t.top.x + 14, t.top.y - 8, w, 17], left = [t.top.x - 14 - w, t.top.y - 8, w, 17];
    const at = [right, left].find((q) => inside(q) && free(q));
    if (at) boxes.push(at);
    items.push({ d: t.foot.d, html: `<g class="disc-item" style="--r:${out.toFixed(2)}">${far ? `<title>${esc(o.name)}: ${esc(far(o.m))}</title>` : ""}${t.draw(c, 1.8, 7)}${icon(o.kind, t.top.x, t.top.y, 19, c)}${at ? `<text x="${n1(at === right ? at[0] : at[0] + w)}" y="${n1(t.top.y + 5)}" text-anchor="${at === right ? "start" : "end"}" class="disc-name" style="fill:${c}">${esc(text)}</text>` : ""}</g>` });
  }
  items = items.sort((a, b) => b.d - a.d).map((i) => i.html).join("");
  const say = !p ? "Finding your direction" : on ? `Straight at ${name}` : `${name} is ${back ? "behind you" : "in front of you"}, ${p.y < 0 ? "below" : "above"}`;
  return `<svg class="disc-svg" viewBox="0 0 ${W} ${Math.ceil(bottom)}" role="img" aria-label="${esc(say)}">${DISC}<path d="${FRONT}" style="fill:${on ? "#5ff0a0" : CYAN}" fill-opacity=".17"/>${RINGS}${wave ? WAVE : ""}<g${stale ? ' opacity=".45"' : ""}>${under}${items}${over}</g>${aimSvg(aim, 104, stale, col).replace('class="aim-svg"', 'class="disc-ball" x="0" y="0"').replace(/<text.*?<\/text>/g, "")}</svg>`;
}
