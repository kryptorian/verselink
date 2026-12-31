// What moves on the round table by itself, on one canvas between the drawing and the voices, at most 30 pictures a
// second and only while the page is seen. The player picks the parts (moves.js); with none of them nothing runs.
import { ROWS } from "./speech.js";
import { part, onPick } from "./moves.js";
const RAD = Math.PI / 180, TAU = Math.PI * 2;
const parts = { sweep: true, globe: true, rings: true, lines: true, alarm: true };
let el = null, geo = null, frame = 0, drawn = 0, late = 0, colors = null;
/** The drawing underneath is new. */
export function wake(scene, g) { el = scene; geo = g; colors = null; el.classList.add("v-table"); go(); }
/** Another look or another tab is shown. */
export function sleep(scene) { scene.classList.remove("v-table", "a-globe", "a-rings"); if (geo) { geo = null; clear(); } }
onPick(() => go());
function clear() { cancelAnimationFrame(frame); frame = 0; const v = el.querySelector(".k-alive"); v.width = v.width; }
function go() {
  if (!geo) return;
  for (const k in parts) parts[k] = part(k);
  const any = Object.values(parts).some(Boolean), c = el.classList;
  c.toggle("a-globe", parts.globe); c.toggle("a-rings", parts.rings);
  if (!any) clear(); else if (!frame) { drawn = 0; frame = requestAnimationFrame(step); }
}
function step(t) {
  frame = requestAnimationFrame(step);
  // A PC that is busy with the game gets half as many.
  const gap = t - drawn;
  if (gap < (late > 20 ? 62 : 30)) return;
  if (drawn && gap < 1000) late = gap > 90 ? Math.min(40, late + 2) : Math.max(0, late - .1);
  drawn = t;
  paint(t / 1000);
}

/** A place on a line of points, `f` from 0 to 1. */
function spot(w, f) {
  if (!w.len) { w.len = [0]; for (let i = 1; i < w.length; i++) w.len.push(w.len[i - 1] + Math.hypot(w[i][0] - w[i - 1][0], w[i][1] - w[i - 1][1])); }
  const d = Math.max(0, Math.min(1, f)) * w.len.at(-1); let j = 1; while (j < w.length - 1 && w.len[j] < d) j++;
  const a = w[j - 1], b = w[j], k = (d - w.len[j - 1]) / (w.len[j] - w.len[j - 1] || 1);
  return [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k];
}
function paint(t) {
  const { cam, list, box, lines } = geo, c = el.querySelector(".k-alive"), q = Math.min(1.25, (devicePixelRatio || 1) * (Number(document.documentElement.style.zoom) || 1), Math.sqrt(3.2e6 / (box[0] * box[1]))), W = Math.round(box[0] * q), H = Math.round(box[1] * q);
  if (c.width !== W || c.height !== H) { c.width = W; c.height = H; }
  const g = c.getContext("2d");
  if (!g) return;
  if (!colors) { const s = getComputedStyle(el), k = {}; colors = (n) => k[n] ??= s.getPropertyValue(`--s-${n}`).trim() || "#4fc8ff"; }
  g.setTransform(q, 0, 0, q, 0, 0); g.clearRect(0, 0, box[0], box[1]); g.lineCap = "round"; g.lineJoin = "round";
  const P = (r, a, y = 0) => cam.at(r * Math.cos(a * RAD), y, -r * Math.sin(a * RAD));
  const line = (pts) => { g.beginPath(); pts.forEach((p, i) => i ? g.lineTo(p[0], p[1]) : g.moveTo(p[0], p[1])); };
  const arc = (r, a0, a1, y = 0) => Array.from({ length: Math.max(3, Math.ceil(Math.abs(a1 - a0) / 4) + 1) }, (_, i, l) => P(r, a0 + (a1 - a0) * i / (Math.max(3, Math.ceil(Math.abs(a1 - a0) / 4) + 1) - 1), y));

  if (parts.sweep) {
    // A radar beam that goes around in nine seconds, brightest at its front, and lights each seat it passes.
    const a = -t * 40 % 360, N = 26;
    g.fillStyle = "#5fd4ff";
    for (let i = 0; i < N; i++) { g.globalAlpha = .17 * (1 - i / N) ** 2; const p = [...arc(6.4, a + i * 2.4, a + i * 2.4 + 2.5), ...arc(17.9, a + i * 2.4 + 2.5, a + i * 2.4)]; line(p); g.fill(); }
    g.strokeStyle = "#bdeeff"; g.lineWidth = 1.8; g.globalAlpha = .75; line([P(6.4, a), P(17.9, a)]); g.stroke();
    for (const x of list) {
      const d = ((x.a - a) % 360 + 360) % 360, l = Math.max(0, 1 - d / 70);
      if (l) { g.globalAlpha = l * .9; g.strokeStyle = colors(x.s[0]); g.lineWidth = 2.5; const r = 1.1 + (1 - l) * 1.1, o = [x.r * Math.cos(x.a * RAD), -x.r * Math.sin(x.a * RAD)]; line(Array.from({ length: 7 }, (_, j) => cam.at(o[0] + r * Math.cos(j * 60 * RAD), .05, o[1] + r * Math.sin(j * 60 * RAD)))); g.stroke(); }
    }
    // Marks that run along the rim, against each other.
    g.lineWidth = 4; g.strokeStyle = "#8fe2ff";
    for (let i = 0; i < 3; i++) { g.globalAlpha = .85; line(arc(18, t * 7 + i * 120, t * 7 + i * 120 + 14)); g.stroke(); g.globalAlpha = .55; line(arc(18.4, -t * 11 + i * 120, -t * 11 + i * 120 + 26)); g.stroke(); }
  }
  if (parts.alarm) for (const x of list) if (x.s[0] === "ask" || x.s[0] === "own") {
    // A call for support spreads over the table from whoever asks.
    const o = [x.r * Math.cos(x.a * RAD), -x.r * Math.sin(x.a * RAD)];
    g.strokeStyle = colors("ask");
    for (let i = 0; i < 3; i++) {
      const f = (t / 2.6 + i / 3) % 1, r = 1 + f * 8;
      g.globalAlpha = (1 - f) ** 1.5 * .95; g.lineWidth = 3.2 * (1 - f) + 1;
      g.beginPath(); let pen = false;
      for (let j = 0; j <= 72; j++) { const px = o[0] + r * Math.cos(j * 5 * RAD), pz = o[1] + r * Math.sin(j * 5 * RAD), p = cam.at(px, .03, pz); if (Math.hypot(px, pz) > 17.9) { pen = false; continue; } pen ? g.lineTo(p[0], p[1]) : g.moveTo(p[0], p[1]); pen = true; }
      g.stroke();
    }
  }
  const quiet = !el.classList.contains("talking"), wide = Math.max(1, cam.at(0, 0, 0)[2] * .055);
  const bars = (back) => {
    if (!parts.rings || !quiet) return;
    // A calm swell instead of silence. The voices take over as soon as somebody speaks.
    geo.bars ??= ROWS.map(([R, n]) => Array.from({ length: n }, (_, i) => { const a = i * 360 / n; return [a, P(R, a), P(R, a, 1)]; }));
    g.beginPath();
    geo.bars.forEach((row, r) => { for (const [a, b, u] of row) { if (a < 180 !== back) continue; const h = .16 + .34 * (.5 + .5 * Math.sin(a * RAD * 3 + (r % 2 ? -1 : 1) * t * 1.5 + r)) ** 2 + .12 * Math.sin(a * 1.7 + t * 5) ** 2; g.moveTo(b[0], b[1]); g.lineTo(b[0] + (u[0] - b[0]) * h, b[1] + (u[1] - b[1]) * h); } });
    g.strokeStyle = "#4fc8ff"; g.lineWidth = wide; g.globalAlpha = .75; g.stroke();
  };
  bars(true);
  if (parts.globe) {
    const [x, y, k] = cam.at(0, 1.7, 0), b = .5 + .5 * Math.sin(t * 1.3), f = g.createRadialGradient(x, y, 0, x, y, k * (2.4 + b * .7));
    f.addColorStop(0, "#ffcf86"); f.addColorStop(1, "transparent"); g.globalAlpha = .12 + .2 * b; g.fillStyle = f; g.fillRect(x - k * 4, y - k * 4, k * 8, k * 8);
    // Its hoops turn in space, so it reads as a globe.
    const hoop = (r, x, z, yaw) => Array.from({ length: 49 }, (_, i) => { const s = i * TAU / 48, a = r * Math.cos(s), v = r * Math.sin(s), yy = v * Math.cos(x), q = -v * Math.sin(x), X = a * Math.cos(z) - yy * Math.sin(z), Y = a * Math.sin(z) + yy * Math.cos(z); return cam.at(X * Math.cos(yaw) + q * Math.sin(yaw), 1.7 + Y, -X * Math.sin(yaw) + q * Math.cos(yaw)); });
    g.strokeStyle = "#ffd59a"; g.lineWidth = 1.6;
    for (const [r, tx, tz, w, al] of [[1.3, .2, 0, 0, .95], [1.3, 1.2, .5, .5, .65], [1.3, 1.2, -.5, .5, .65], [1.3, 1.5, 1.4, .5, .65], [.85, .9, 0, -.9, .8], [.85, 1.2, 1.1, -.9, .8], [.85, 1.2, 2.1, -.9, .8]]) { g.globalAlpha = al; line(hoop(r, tx, tz, t * w)); g.stroke(); }
  }
  bars(false);
  if (parts.lines) {
    const comet = (w, f, color, long, size, al = 1) => {
      if (f < 0 || f > 1 + long) return;
      // A tail that gets thin and pale, and a bright head.
      const N = 14, at = (i) => spot(w, f - long * i / N), wide = size * spot(w, f)[2] * .2;
      g.strokeStyle = color;
      for (let i = N; i > 0; i--) { if (f - long * i / N > 1 || f - long * (i - 1) / N < 0) continue; const a = at(i), b = at(i - 1), k = 1 - i / (N + 1); g.globalAlpha = al * k * k; g.lineWidth = Math.max(1, wide * k); g.beginPath(); g.moveTo(a[0], a[1]); g.lineTo(b[0], b[1]); g.stroke(); }
      if (f <= 1) { const p = at(0); g.globalAlpha = al; g.fillStyle = "#fff"; g.beginPath(); g.arc(p[0], p[1], wide * .62, 0, TAU); g.fill(); }
    };
    // Each pilot's line is alive: a spark to the station and one back, never all at once.
    list.forEach((x, i) => { if (x.p.away) return; const w = [P(x.r - 1.3, x.a, .1), P(6.3, x.a, .1)], f = (t / 3.4 + i * .29) % 1; comet(w, f * 2.4, "#5fd4ff", .35, .8, .95); comet([w[1], w[0]], f * 2.4 - 1.2, "#ffcf7d", .35, .8, .8); });
    for (const { way, k, soft } of lines) {
      if (soft) comet(way, (t / 5) % 1.15, colors(k), .08, .8, .7);
      else if (k === "dir") { if (!quiet) continue; comet(way, (t / 2.6) % 1.25, colors(k), .14, 1.1); comet(way.back ??= [...way].reverse(), (t / 2.6 + .6) % 1.25, colors(k), .14, 1.1); }
      else for (let i = 0; i < 2; i++) comet(way, (t / 2.8 + i * .57) % 1.14, colors(k), .14, 1.4);
    }
  }
  g.globalAlpha = 1;
}
