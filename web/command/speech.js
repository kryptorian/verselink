// Who speaks right now, and the moving picture of it in the Roleplay look: bars around the station, a wave from
// the seat to the middle, and rings around the badge. It moves only while somebody is heard. The radio's own calls
// and the player's talk key come with their loudness; so does the channel on the PC with the bot. Squadmates' PCs
// know only that somebody speaks, so there the wave keeps an even rhythm. No sound and no words come through here.
import { onPick, part, picked } from "./moves.js";
const RAD = Math.PI / 180, STEP = 40, KEEP = 40;
const now = () => performance.now();
/** Rows of bars around the station: how far out, and how many. */
export const ROWS = [[4.1, 180], [5, 216], [5.9, 252]];

/** Everybody who speaks or just stopped: key -> { station, start, ms, levels, step, live, level, at, past }. */
const on = new Map();
let changed = () => {}, el = null, geo = null, frame = 0, colors = null;
const key = (station, who) => station ? "*" : who.trim().toLowerCase();

/** Something between 0 and 1 that goes like speech, for a voice whose loudness isn't known. */
function rhythm(t) {
  const s = t / 1000, word = Math.sin(s * 2.1) + Math.sin(s * 3.7 + 1) > -1.1 ? 1 : .12;
  return word * (.3 + .7 * Math.abs(Math.sin(s * 8.3 + Math.sin(s * 2.9)))) * (.75 + .25 * Math.sin(s * 5.3));
}
function level(k, t) {
  if (k.end || t < k.start) return 0;
  if (k.live) return k.level ?? rhythm(t - k.start);
  return k.levels?.length ? k.levels[Math.floor((t - k.start) / k.step)] ?? 0 : rhythm(t - k.start);
}
const over = (k, t) => k.end || (k.live ? t - k.at > (k.level == null ? 60_000 : k.own ? 25_000 : 2000) : t > k.start + k.ms);

let told = "", timer = 0;
/** Those who are heard at this moment, as the keys that `is` knows. */
const heard = (t = now()) => [...on].filter(([, k]) => t >= k.start && !over(k, t)).map(([n]) => n);
export const speaks = (station, who = "") => { const k = on.get(key(station, who)), t = now(); return !!k && t >= k.start && !over(k, t); };
/** Looks who started or stopped, and comes back while anybody is on the list. */
function watch() {
  clearTimeout(timer);
  const t = now(), s = heard(t).join("\n");
  for (const [n, k] of on) if (over(k, t) && !(k.end ??= t, t - k.end < 900)) on.delete(n);
  if (s !== told) { told = s; changed(); }
  if (on.size) {
    // No new picture for most of a second, though the window is open: the full waves are too much right now.
    if (document.hidden) last = t;
    if (frame && el?.classList.contains("talking") && !document.hidden && t - last > 700 && slow < SLOW) slow = SLOW;
    timer = setTimeout(watch, 120);
    run();
  }
}
function add(station, who, k) {
  const id = key(station, who), was = on.get(id);
  on.set(id, { station, start: now(), at: now(), past: was?.past ?? [], ...k });
  watch();
}

/** One line of the radio, or somebody the bot hears ("live" comes with more in `live`). */
export function line(m) {
  if ("live" in m || !m.who) return;
  add(m.station === true, m.who, { start: now() + (m.after || 0), ms: m.ms || 0, levels: m.levels, step: m.step || STEP });
}
export function live({ who, on: yes, level: l }) {
  const k = on.get(key(false, who));
  if (!yes) { if (k?.live) { k.end ??= now(); watch(); } return; }
  if (k?.live && !k.end) { k.at = now(); if (l != null) k.level = l; } else add(false, who, { live: true, level: l });
}
/** The player's own talk key. */
export function mine(m, who) {
  const k = on.get(key(false, who));
  if (m.phase === "open") add(false, who, { live: true, own: true, level: 0 });
  else if (k?.own && m.phase === "level") { k.level = m.level; k.at = now(); }
  else if (k?.own && m.phase !== "opening") { k.end ??= now(); watch(); }
}
export function hush() { on.clear(); watch(); }

const LIGHT = .75;
/** Points for waiting on pictures. From SLOW on it stays light, until the page loads again. */
const SLOW = 6;
let slow = 0, last = 0;
/** "full"; "light" in Performance Mode unless the player picked their own, or where the full picture came too slowly:
    fewer pictures, only the bars and the wave; "still" where the player doesn't want the voices to move. */
export function moves() {
  if (!part("voice")) return "still";
  const c = document.documentElement.classList;
  return slow >= SLOW || (!picked() && (c.contains("perf") || c.contains("hud-off"))) ? "light" : "full";
}
onPick(() => { if (el && geo && still()) { stop(); mark(); } changed(); run(); });
const still = () => moves() === "still";
/** For a recorded test: how many pictures the waves got, and how long somebody spoke. */
const shown = { n: 0, ms: 0, light: 0 };
export function pictures() { const r = { ...shown }; shown.n = shown.ms = shown.light = 0; return r; }
/** The drawing underneath is new: `g` tells where everything is. null: another look is shown. */
export function place(scene, g) { el = scene; geo = g; colors = null; if (!g) stop(); else { mark(); run(); } }
export const onChange = (f) => { changed = f; };

/** Puts the badge of whoever speaks forward; `l` is how loud each one is. */
function mark(l) {
  for (const e of el.querySelectorAll(".v-seat")) {
    const id = "station" in e.dataset ? "*" : key(false, e.dataset.name ?? ""), yes = !!on.get(id) && heard().includes(id);
    e.classList.toggle("on-air", yes);
    if (l?.has(id)) e.style.setProperty("--lv", l.get(id).toFixed(2)); else e.style.removeProperty("--lv");
  }
}
function stop() {
  cancelAnimationFrame(frame);
  frame = 0;
  if (!el) return;
  el.classList.remove("talking", "light");
  before = 0;
  const c = el.querySelector(".k-voice");
  c.width = c.width; // empties it, whatever its scale was
}
let drawn = 0, before = 0;
function run() { if (!frame && geo && on.size && !still()) { drawn = 0; frame = requestAnimationFrame(step); } }
function step(t) {
  frame = 0;
  if (!geo || !on.size || still()) { stop(); if (geo) mark(); return; }
  frame = requestAnimationFrame(step);
  // 30 pictures a second are plenty for this, and 20 for the light one.
  const how = moves(), gap = t - before;
  if (t - drawn < (how === "light" ? 45 : 30)) return;
  drawn = t;
  if (before) {
    shown.n++; shown.ms += gap;
    if (how === "light") shown.light++;
    else if (slow < SLOW) slow = gap > 110 ? slow + Math.min(4, gap / 110) : Math.max(0, slow - .5);
  }
  before = t;
  last = now();
  paint(now(), how === "light");
}

/** `n` + 1 places evenly along a line of points [x, y, size], each with the direction across it. */
function along(pts, n) {
  const at = [0];
  for (let i = 1; i < pts.length; i++) at.push(at[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
  let j = 1;
  return Array.from({ length: n + 1 }, (_, i) => {
    const d = at.at(-1) * i / n;
    while (j < pts.length - 1 && at[j] < d) j++;
    const a = pts[j - 1], b = pts[j], l = at[j] - at[j - 1] || 1, f = Math.min(1, (d - at[j - 1]) / l);
    return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f, (a[1] - b[1]) / l, (b[0] - a[0]) / l];
  });
}
const noise = (i, n) => { const x = Math.sin(i * 127.1 + n * 311.7) * 43758.5453; return x - Math.floor(x); };
function paint(t, light) {
  const { cam, list, rem, box } = geo, c = el.querySelector(".k-voice"), q = Math.min(light ? LIGHT : 1.25, (devicePixelRatio || 1) * (Number(document.documentElement.style.zoom) || 1));
  const w = Math.round(box[0] * q), h = Math.round(box[1] * q);
  if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }
  const g = c.getContext("2d");
  if (!g) return stop();
  if (!colors) { const s = getComputedStyle(el); colors = (k) => k === "" ? "#4fc8ff" : k === "*" ? "#ffc878" : s.getPropertyValue(`--s-${k}`).trim() || "#4fc8ff"; }
  g.setTransform(q, 0, 0, q, 0, 0);
  g.clearRect(0, 0, box[0], box[1]);
  g.lineCap = "round";
  el.classList.add("talking");
  el.classList.toggle("light", light);

  // How loud each voice is, and was: the wave runs on from there.
  const who = [], now_ = new Map();
  for (const [id, k] of on) {
    const x = k.station ? null : list.find((x) => key(false, x.p.name) === id);
    if (!k.station && !x) continue;
    const n = Math.floor(t / STEP), l = level(k, t);
    k.sm = (k.sm ?? 0) + (l - (k.sm ?? 0)) * (l > (k.sm ?? 0) ? .6 : .28);
    for (let i = Math.min(KEEP, n - (k.n ?? n - 1)); i > 0; i--) k.past.unshift(k.sm);
    k.n = n;
    k.past.length = Math.min(k.past.length, KEEP);
    now_.set(id, k.sm);
    who.push({ k, x, c: k.station ? "*" : x.s[0], a: x?.a, way: geo.ways?.get(id) });
  }
  if (!light) mark(now_);
  const P = (r, a, y = 0) => cam.at(r * Math.cos(a * RAD), y, -r * Math.sin(a * RAD)), path = (pts) => { g.beginPath(); pts.forEach((p, i) => i ? g.lineTo(p[0], p[1]) : g.moveTo(p[0], p[1])); };

  // The bars: from a pilot the wave runs in and along the rows, from the station outwards all around.
  geo.bars ??= ROWS.map(([R, n]) => Array.from({ length: n }, (_, i) => { const a = i * 360 / n; return [a, P(R, a), P(R, a, 1)]; }));
  const wide = Math.max(1, cam.at(0, 0, 0)[2] * .055), beat = Math.floor(t / 90);
  const rows = (back) => {
    const paths = new Map();
    geo.bars.forEach((row, r) => row.forEach(([a, b, u], i) => {
      if (a < 180 !== back) return;
      let tall = .13, top = .1, col = "";
      for (const { k, c, a: from, way } of who) {
        // A direct call goes past the station.
        if (way) continue;
        const d = from == null ? 0 : Math.abs((a - from + 540) % 360 - 180);
        if (d > 80) continue;
        const past = k.past[from == null ? 1 + r * 3 : Math.floor(d / 7) + (2 - r) * 2] ?? 0;
        const add = past * (from == null ? 1.15 : 1.5 * Math.exp(-d * d / 900)) * (.35 + 1.1 * noise(i + r * 400, beat)) * (1.15 - r * .15);
        tall += add;
        if (add > top) { top = add; col = c; }
      }
      tall = Math.min(2.6, tall);
      const p = paths.get(col) ?? paths.set(col, [new Path2D(), new Path2D()]).get(col), x = b[0] + (u[0] - b[0]) * tall, y = b[1] + (u[1] - b[1]) * tall;
      p[0].moveTo(b[0], b[1]); p[0].lineTo(x, y);
      p[1].moveTo(b[0], b[1]); p[1].lineTo((b[0] + x) / 2, (b[1] + y) / 2);
    }));
    g.lineWidth = wide;
    for (const [k, [far, near]] of paths) { g.strokeStyle = colors(k); g.globalAlpha = k ? .62 : .42; g.stroke(far); g.globalAlpha = k ? .9 : .6; g.stroke(near); }
  };
  rows(true);
  // The core stands in front of the row behind it.
  const [cx, cy, ck] = cam.at(0, 1.7, 0);
  g.globalAlpha = 1; g.globalCompositeOperation = "destination-out";
  g.beginPath(); g.arc(cx, cy, ck * 1.32, 0, 7); g.fill();
  g.globalCompositeOperation = "source-over";
  const glow = (x, y, r, color, a) => { const f = g.createRadialGradient(x, y, 0, x, y, r); f.addColorStop(0, color); f.addColorStop(1, "transparent"); g.globalAlpha = a; g.fillStyle = f; g.fillRect(x - r, y - r, 2 * r, 2 * r); };
  const st = who.find((x) => x.k.station);
  if (st) {
    const l = st.k.sm;
    if (!light) glow(cx, cy, ck * (2.2 + 2.2 * l), colors("*"), .2 + .55 * l);
    g.strokeStyle = "#ffe6bd"; g.lineWidth = 1.8;
    for (let i = 0; i < 3; i++) { const p = st.k.past[i * 4] ?? 0; g.globalAlpha = .75 * p; g.beginPath(); g.arc(cx, cy, ck * (1.4 + i * .42 + p * .3), 0, 7); g.stroke(); }
  }
  rows(false);

  // The station's voice on its way out to everybody.
  if (st) {
    g.strokeStyle = colors("*"); g.lineWidth = 3;
    for (const x of list) if (!x.p.away) for (let i = 0; i < 2; i++) {
      const f = ((t - st.k.start) / 900 + i / 2) % 1, p = st.k.past[Math.floor(f * 14)] ?? 0, r = 6.3 + (x.r - 7.8) * f;
      g.globalAlpha = Math.min(1, p * 1.8) * (1 - f * .5);
      path([P(r, x.a, .1), P(r + .55, x.a, .1)]); g.stroke();
    }
  }
  for (const { k, x, c: s, way } of who) {
    if (!x) continue;
    const color = colors(s), l = k.sm, [sx, sy, sk] = P(x.r, x.a);
    // Rings on the floor around the seat.
    g.strokeStyle = color; g.lineWidth = 2;
    if (!light) for (let i = 0; i < 3; i++) {
      const f = ((t - k.start) / 1300 + i / 3) % 1, r = 1 + f * 1.5, p = k.past[Math.floor(f * 18)] ?? 0;
      g.globalAlpha = Math.min(1, p * 1.5) * (1 - f);
      const o = [x.r * Math.cos(x.a * RAD), -x.r * Math.sin(x.a * RAD)];
      path(Array.from({ length: 7 }, (_, j) => cam.at(o[0] + r * Math.cos(j * 60 * RAD), .05, o[1] + r * Math.sin(j * 60 * RAD)))); g.stroke();
    }
    if (!light) glow(sx, sy - sk * .4, sk * (1.6 + l), color, .12 + .4 * l);
    // The voice on its way from the seat to the station, or to the other pilot of a direct call.
    const N = way ? 90 : 44, line = along(way ?? [P(x.r - 1.2, x.a, .3), P(6.2, x.a, .3)], N);
    for (const [m, al, lw] of [[1, .95, 2.4], [-.6, .4, 1.4]]) {
      g.globalAlpha = al * Math.min(1, .25 + l * 1.4); g.lineWidth = lw;
      path(Array.from({ length: N + 1 }, (_, i) => { const f = i / N, p = k.past[Math.floor(f * 12)] ?? 0, b = line[i], d = m * p * .8 * b[2] * Math.sin(Math.PI * f) * Math.sin(f * (way ? 60 : 26) - t / 55); return [b[0] + b[3] * d, b[1] + b[4] * d]; }));
      g.stroke();
    }
    if (light) continue;
    // Around the badge.
    const e = [...el.querySelectorAll(".v-seat")].find((e) => key(false, e.dataset.name ?? "") === key(false, x.p.name))?.querySelector(".k-av");
    if (e) { const b = e.closest(".v-seat"), z = e.offsetWidth, bx = parseFloat(b.style.left), by = parseFloat(b.style.top) + z / 2; glow(bx, by, z * (.85 + .5 * l), color, .25 + .65 * l); }
  }
  g.globalAlpha = 1;
}

/** What the example squad says, over and over: [who, words]. "" is the station. */
const PLAY = [["Viper", "Engine is dead"], ["", "Viper needs support. Who can go?"], ["Doc", "On the way."], ["", "Doc is on the way."], ["Raven", "On the way."], ["Nomad", "Hold on."], ["", "Doc, bring a repair tool, please."], ["Atlas", "Can't come."]];
let play = 0;
export function example(yes, station = "Command") {
  clearTimeout(play);
  if (!yes) return hush();
  let i = 0;
  const next = () => {
    const [who, text] = PLAY[i++ % PLAY.length], ms = 700 + text.length * 75;
    if (!document.hidden) line({ who: who || station, station: !who, ms });
    play = setTimeout(next, ms + 900);
  };
  play = setTimeout(next, 800);
}
