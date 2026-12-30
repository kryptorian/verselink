// Drawings for finding a marker in space: where it is seen from your nose, and the way there.
// Display only. Your direction comes from how you flew between two /showlocation (nav/aim.rs).
import { span } from "./when.js";

const rad = (d) => (d * Math.PI) / 180;
const CYAN = "rgb(var(--k3fe0ff, 63, 224, 255))", LINE = "rgba(var(--k3fe0ff, 63, 224, 255), .45)";
const colour = (off) => (off < 10 ? "#5ff0a0" : off < 45 ? "#ffc45a" : "#ff6b6b");

/** "35° right, then 10° up" */
export function turnText(a) {
  const r = Math.round(Math.abs(a.right)), u = Math.round(Math.abs(a.up));
  return [r >= 3 && `${r}° ${a.right > 0 ? "right" : "left"}`, u >= 3 && `${u}° ${a.up > 0 ? "up" : "down"}`].filter(Boolean).join(", then ") || "Straight at it";
}

/** Where the marker is around your ship: { x (right), y (up), ahead }, parts of a unit vector; null: side not known. */
export function around(a) {
  if (a.step) return null;
  if (a.right == null) return a.off < 5 ? { x: 0, y: 0, ahead: 1 } : null;
  const u = rad(a.up), r = rad(a.right);
  return { x: Math.cos(u) * Math.sin(r), y: Math.sin(u), ahead: Math.cos(u) * Math.cos(r) };
}
/** Something like a glass ball around your ship, seen from behind it: the cross is your nose. A full dot: the marker is
 *  in front of you; a hollow one: behind you. The full dot in the middle: straight at it. `stale`: you turned since. */
export function aimSvg(a, size, stale = false, tint = "") {
  const C = 100, R = 80, p = around(a), n1 = (v) => v.toFixed(1);
  // The ball's lines, bent as on a globe.
  const bow = [30, 60].map((d) => n1(R * Math.sin(rad(d)))), net = bow.map((b) => `<ellipse cx="${C}" cy="${C}" rx="${b}" ry="${R}"/><ellipse cx="${C}" cy="${C}" rx="${R}" ry="${b}"/>`).join("");
  let mark = "", rim = CYAN;
  if (a.step === 1) mark = [0, 1, 2].map((i) => `<path d="M${C - 16 + i * 4} ${128 - i * 26} L${C} ${112 - i * 26} L${C + 16 - i * 4} ${128 - i * 26}" fill="none" stroke="#ffc45a" stroke-width="4" opacity="${1 - i * 0.25}"/>`).join("");
  else if (a.step === 2) {
    // Only how far off is known yet: it is somewhere on this ring.
    const r = a.off == null ? 0 : Math.sin(rad(a.off)) * R;
    mark = `${r > 6 ? `<circle cx="${C}" cy="${C}" r="${n1(r)}" fill="none" stroke="#ffc45a" stroke-width="2.5" stroke-dasharray="${a.off < 90 ? "9 5" : "2 7"}" opacity=".75"/>` : ""}<path d="M${C} ${C - 10} V46" stroke="#ffc45a" stroke-width="7"/><path d="M${C} 26 l15 22 h-30 z" fill="#ffc45a"/><text x="${C}" y="150" class="aim-t">nose up 45°</text>`;
  } else if (p) {
    const front = p.ahead >= 0, off = a.off ?? 0, col = tint || (front ? colour(off) : "#ff6b6b"), l = Math.hypot(p.x, p.y), X = C + p.x * R, Y = C - p.y * R, r = front ? 9 + 4 * p.ahead : 10;
    rim = front && off < 5 ? "#5ff0a0" : CYAN;
    // Behind you the dot goes out to the rim first: that way to turn.
    const ux = l > 0.02 ? p.x / l : 1, uy = l > 0.02 ? p.y / l : 0, lead = front ? (l * R > 34 ? [14, l * R - r - 5] : null) : R - l * R > 24 ? [l * R + r + 5, R - 4] : null;
    const at = (d) => `${n1(C + ux * d)} ${n1(C - uy * d)}`;
    mark = `<g opacity="${stale ? 0.45 : 1}">${lead ? `<path d="M${at(lead[0])}L${at(lead[1])}" stroke="${col}" stroke-width="2.5" stroke-dasharray="3 5" stroke-linecap="round"/>` : ""}${front
      ? `<circle cx="${n1(X)}" cy="${n1(Y)}" r="${n1(r + 4)}" fill="${col}" opacity=".28"/><circle cx="${n1(X)}" cy="${n1(Y)}" r="${n1(r)}" fill="${col}" stroke="rgba(2,8,14,.85)" stroke-width="1.5"/>`
      : `<circle cx="${n1(X)}" cy="${n1(Y)}" r="${r}" fill="rgba(2,8,14,.55)" stroke="${col}" stroke-width="4"/>`}</g>`;
  }
  return `<svg class="aim-svg" viewBox="0 0 200 200" width="${size}" height="${size}" role="img" aria-label="${p ? (p.ahead < 0 ? "The waypoint is behind you" : a.off < 5 ? "Straight at the waypoint" : "The waypoint is in front of you") : "Finding your direction"}">
    <circle cx="${C}" cy="${C}" r="${R}" style="fill:rgba(var(--k040e18, 4, 14, 24), .6);stroke:${rim}" stroke-width="3"/>
    <g fill="none" style="stroke:${LINE}" stroke-width="1" opacity=".6">${net}<path d="M${C - R} ${C}H${C + R}M${C} ${C - R}V${C + R}"/></g>
    <path d="M${C} 4l7 10h-14z" style="fill:${rim}"/><path d="M4 ${C}h10M186 ${C}h10M${C} 186v10" style="stroke:${LINE}" stroke-width="3"/>
    <path d="M${C - 22} ${C}h13M${C + 9} ${C}h13M${C} ${C - 22}v13M${C} ${C + 9}v13" style="stroke:${rim}" stroke-width="3"/>
    ${mark}</svg>`;
}

/**
 * The way from where you set out (left) to the marker (right), with you on it: `p` = { from, left
 * (metres), off (degrees), max (m/s or 0) }. The marks along the rest are the times at max speed.
 */
export function wayBar(p) {
  const A = 14, B = 306, Y = 24, x = A + Math.max(0, Math.min(1, 1 - p.left / Math.max(p.from, 1))) * (B - A), off = p.off ?? 0;
  const s = p.max > 0 ? p.left / p.max : 0;
  const ticks = s >= 4 && B - x > 150 ? [1, 2, 3].map((i) => { const t = x + ((B - x) * i) / 4; return `<path d="M${t.toFixed(1)} ${Y - 4}v8" style="stroke:${LINE}" stroke-width="1.5"/><text x="${t.toFixed(1)}" y="${Y + 19}" class="aim-t small">${span((s * i) / 4)}</text>`; }).join("") : "";
  const a = rad(Math.min(70, off)), len = 46;
  const course = off >= 5 ? `<path d="M${x} ${Y} l${(Math.cos(a) * len).toFixed(1)} ${(-Math.sin(a) * Math.min(len, 22)).toFixed(1)}" stroke="#ffc45a" stroke-width="2" stroke-dasharray="4 3"/>` : "";
  return `<svg class="way-svg" viewBox="0 0 320 48" role="img" aria-label="Estimated way to the marker">
    <path d="M${x} ${Y}H${B}" style="stroke:${LINE}" stroke-width="2" stroke-dasharray="5 4"/><path d="M${A} ${Y}H${x}" style="stroke:${CYAN}" stroke-width="3"/>
    <circle cx="${A}" cy="${Y}" r="4" style="fill:${CYAN}"/>${ticks}${course}
    <path d="M${B} ${Y - 8} l8 8 -8 8 -8 -8 z" fill="#5ff0a0"/>
    <path d="M${(x + 9).toFixed(1)} ${Y} l-15 -7 4 7 -4 7 z" fill="#fff" stroke="rgba(2,8,14,.9)"/></svg>`;
}

// ---- how fast this ship goes: the game doesn't say, so your number, or the fastest seen so far
const TOP = "scdash.topSpeed", SET = "scdash.maxSpeed";
const read = (k) => { try { return JSON.parse(localStorage.getItem(k)) ?? {}; } catch { return {}; } };
const write = (k, v) => { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* storage blocked */ } };
let top = null;

export const shipName = (frame) => frame?.vehicle?.state?.name || "";
/** Call with frames outside quantum travel. */
export function seeSpeed(frame) {
  const n = shipName(frame), v = frame?.vehicle?.state?.flight?.instruments?.speed;
  if (!n || !(v > 0) || v > 2500) return;
  top ??= read(TOP);
  if (v > (top[n] ?? 0) + 5) { top[n] = Math.round(v); write(TOP, { ...read(TOP), [n]: top[n] }); }
}
export function maxSpeed(frame) {
  const n = shipName(frame), set = read(SET)[n];
  return { ship: n, set: set ?? null, seen: read(TOP)[n] ?? 0, value: set ?? read(TOP)[n] ?? 0 };
}
export function setMaxSpeed(ship, v) {
  const all = read(SET);
  if (v > 0) all[ship] = Math.min(5000, Math.round(v)); else delete all[ship];
  write(SET, all);
}
