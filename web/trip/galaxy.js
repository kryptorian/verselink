// The galaxy view of the Exploration page: the star systems you know, joined by jump routes, in space dust.
// The routes everybody can fly are drawn from the start; your own jumps, those from shared spots and the lines
// you add yourself come on top. Where the systems stand is our own arrangement, not the game's star map.
import { dice } from "./artwork.js";
import { camera } from "./camera.js";
import { coloursOf } from "./systems.js";
import { puff, rgbOf } from "./puffs.js";
import { esc, ease, ramp } from "./chartkit.js";
import { ask } from "/dialog.js";

const TAU = Math.PI * 2, FAR = 36, NEAR = 8, LIMIT = 80; // how far away you look from: at first, before a system opens, at most
/** Ours, so the best known three stand well apart; the others find a place by themselves. X, Y and height. */
const PLACES = { Stanton: [-9, 3, 1], Pyro: [5, -5, 0.6], Nyx: [2, 9, 2.4] };
const STARS = { Stanton: "#ffd98a", Pyro: "#ff9a5c", Nyx: "#dfeaff" }, TINTS = ["#ffcf8a", "#bcdcff", "#ffb0a0", "#fff0d0", "#a9c8ff"];
const starColour = (n) => STARS[n] ?? TINTS[Math.floor(dice(n)() * TINTS.length)];
const FRAME = 33; // ms between two pictures while only the lights move

const mid3 = (a, b, k) => a.map((v, i) => v + (b[i] - v) * k), long3 = (a, b) => Math.hypot(...a.map((v, i) => v - b[i]));
/** How far a point is from the line between two others. */
function off(p, a, b) {
  const d = b.map((v, i) => v - a[i]), l = d.reduce((s, v) => s + v * v, 0) || 1, k = Math.max(0, Math.min(1, p.reduce((s, v, i) => s + (v - a[i]) * d[i], 0) / l));
  return long3(p, mid3(a, b, k));
}

/** Where the systems stand: the known three, then each beside one it is joined to, where there is most room. */
export function standing(systems, links) {
  const at = new Map(systems.filter((s) => PLACES[s.name]).map((s) => [s.name, PLACES[s.name]]));
  let rest = systems.map((s) => s.name).filter((n) => !at.has(n));
  while (rest.length) {
    const next = rest.find((n) => links.some((l) => (l.a === n && at.has(l.b)) || (l.b === n && at.has(l.a)))) ?? rest[0];
    const by = links.map((l) => (l.a === next ? l.b : l.b === next ? l.a : null)).find((n) => at.has(n)), from = at.get(by) ?? [0, 2, 0], rnd = dice(next), turn = rnd() * TAU, r = by ? 12.5 : 19;
    const spots = Array.from({ length: 16 }, (_, i) => { const a = turn + (i / 16) * TAU; return [from[0] + Math.cos(a) * r, from[1] + Math.sin(a) * r, (rnd() - 0.5) * 5]; });
    const room = (p) => Math.min(99, ...[...at.values()].map((q) => long3(q, p)));
    at.set(next, spots.sort((a, b) => room(b) - room(a))[0]);
    rest = rest.filter((n) => n !== next);
  }
  return at;
}
/** A star system on it: its outermost place this far from its star, and the jump points this far. */
export const EDGE = 2.4, GATE = 2.9;

/** `onEnter(system, how)`: you flew into one; how: { bear, tip, one }, `one`: pixels from its star to EDGE; `onLine(a, b)`, `onRemove(a, b)`: change the player's own lines (without `b` a system). */
export function makeGalaxy(el, { onEnter, onLine, onRemove, facing = () => [0, 0] }) {
  el.innerHTML = `<canvas class="gx-map" aria-label="Star systems joined by jump routes"></canvas><div class="gx-top"><button type="button" class="btn small" data-g="add">＋ Add a line</button><button type="button" class="btn small" data-g="all">Whole galaxy</button></div><aside class="ch-info" hidden></aside>
    <form class="gx-form" hidden><b>Join two star systems</b><label>From <input name="a" list="gx-names" maxlength="30" autocomplete="off" required></label><label>To <input name="b" list="gx-names" maxlength="30" autocomplete="off" placeholder="empty: only add the system"></label><datalist id="gx-names"></datalist><div class="row"><button class="btn small primary" type="submit">Add</button><button class="btn small" type="button" data-g="close">Close</button></div><ul></ul></form>
    <footer class="ch-bar gx-bar"><span><i></i>Jump route</span><span><i class="mine"></i>You jumped it</span><span><i class="own"></i>Added by you</span><span><i class="spot"></i>From a jump point on your map</span></footer>`;
  const canvas = el.querySelector("canvas"), c = canvas.getContext("2d"), info = el.querySelector(".ch-info"), form = el.querySelector("form");
  const still = () => document.documentElement.classList.contains("hud-off");
  let W = 900, H = 520, F = 900, view = null, active = false, raf = 0, last = 0, key = "", dirty = true;
  let bear = 0.35, tip = 0.95, dist = FAR, at = [0, 2, 0], flight = null, over = null, stars = new Map(), lines = [], dust = [], sky = [];

  function arrange(v) {
    const at = standing(v.systems, v.links);
    stars = new Map(v.systems.map((s) => [s.name, { ...s, p: at.get(s.name) }]));
    lines = v.links.filter((l) => stars.has(l.a) && stars.has(l.b)).map((l) => {
      const A = stars.get(l.a), B = stars.get(l.b), gate = (s, o) => { const own = s.gates?.[o.name], a = Math.atan2(o.p[1] - s.p[1], o.p[0] - s.p[0]); return own ? [s.p[0] + own[0], s.p[1] + own[1], s.p[2]] : [s.p[0] + Math.cos(a) * GATE, s.p[1] + Math.sin(a) * GATE, s.p[2]]; }, a = gate(A, B), b = gate(B, A), top = mid3(a, b, 0.5);
      top[2] += long3(a, b) * 0.13;
      return { ...l, A, B, pts: Array.from({ length: 41 }, (_, i) => mid3(mid3(a, top, i / 40), mid3(top, b, i / 40), i / 40)) };
    });
    // Dust everywhere but around what you know; around a system gas in its own colours.
    const rnd = dice("galaxy"), all = [...stars.values()], reach = Math.max(26, ...all.map((s) => Math.hypot(s.p[0], s.p[1]))) + 16;
    dust = [];
    for (let i = 0; i < 560; i++) {
      const a = rnd() * TAU, r = reach * Math.sqrt(rnd()), p = [Math.cos(a) * r, Math.sin(a) * r, (rnd() - 0.5) * 6], size = 6 + rnd() * 7, near = all.map((s) => ({ s, d: long3(s.p, p) })).sort((x, y) => x.d - y.d)[0];
      const room = Math.min(near ? near.d - 6.5 : 9, ...lines.map((l) => off(p, l.pts[0], l.pts[40]) - 2.8)), o = ramp(-1, 3, room) * 0.36;
      const colours = coloursOf(near && near.d < 9 + rnd() * 5 ? near.s.name : "").dust;
      if (o > 0.02) dust.push({ p, size, o, img: puff(colours[Math.floor(rnd() * 3)], i % 4), near: 0.55 });
    }
    for (const s of all) { const cs = coloursOf(s.name), set = [cs.gate[2], cs.gate[2], cs.gate[1]].map(rgbOf); for (let i = 0; i < 24; i++) { const a = rnd() * TAU, r = 2.4 + rnd() * 4.8; dust.push({ p: [s.p[0] + Math.cos(a) * r, s.p[1] + Math.sin(a) * r, s.p[2] - 1 - rnd() * 2.2], size: 3 + rnd() * 3, o: (i % 3 === 2 ? 0.1 : 0.32) * (s.places || s.here ? 1 : 0.6), img: puff(set[i % 3], i % 4), near: 0.3 }); } }
  }
  const middle = () => { const p = [...stars.values()].map((s) => s.p); return p.length ? [0, 1, 2].map((i) => (Math.min(...p.map((q) => q[i])) + Math.max(...p.map((q) => q[i]))) / 2) : [0, 2, 0]; };
  const whole = () => { const m = middle(); return { p: m, d: Math.min(LIMIT, Math.max(FAR, 14 + 1.75 * Math.max(...[...stars.values()].map((s) => long3(s.p, m)))) * (W < H ? 1.35 : 1)) }; };

  let cam = camera();
  /** On the map: x, y, how far away and pixels to one unit there; null: behind you. */
  const pr = (p) => { const q = cam.to(p[0] - at[0], p[1] - at[1], p[2] - at[2]), d = dist - q.d; return d < 0.2 ? null : { x: W / 2 + (q.x * F) / d, y: H / 2 - (q.y * F) / d, d, k: F / d }; };
  function glow(q, r, colour, o = 1) {
    if (r < 0.5) return;
    const g = c.createRadialGradient(q.x, q.y, 0, q.x, q.y, r), rgb = rgbOf(colour);
    g.addColorStop(0, "#fff"); g.addColorStop(0.14, colour); g.addColorStop(0.32, `rgba(${rgb}, .4)`); g.addColorStop(1, `rgba(${rgb}, 0)`);
    c.globalAlpha = o; c.fillStyle = g; c.beginPath(); c.arc(q.x, q.y, r, 0, 7); c.fill(); c.globalAlpha = 1;
  }
  function write(text, x, y, size, colour, o = 1) {
    c.globalAlpha = o; c.font = `600 ${size}px ${getComputedStyle(el).fontFamily}`; c.textAlign = "center"; c.lineJoin = "round"; c.lineWidth = 4; c.strokeStyle = "rgba(2, 5, 10, .85)";
    c.strokeText(text, x, y); c.fillStyle = colour; c.fillText(text, x, y); c.globalAlpha = 1;
  }

  const back = document.createElement("canvas"), soft = document.createElement("canvas");
  let behind = ""; // what `back` was drawn for
  /** Stars and dust. They only change when you look from elsewhere; dust is soft, so a quarter of the pixels do. */
  function backdrop() {
    const k = [canvas.width, canvas.height, bear, tip, dist, ...at].join();
    if (k === behind) return;
    behind = k;
    [back.width, back.height] = [canvas.width, canvas.height]; [soft.width, soft.height] = [W / 2, H / 2].map(Math.ceil);
    const b = back.getContext("2d"), s1 = soft.getContext("2d"), d1 = canvas.width / W;
    b.scale(d1, d1); s1.scale(0.5, 0.5);
    b.fillStyle = "#02050a"; b.fillRect(0, 0, W, H);
    for (const s of sky) { const q = cam.to(...s.p); if (q.d > -0.05) continue; b.globalAlpha = s.o; b.fillStyle = s.c; b.fillRect(W / 2 + (q.x * F) / -q.d, H / 2 - (q.y * F) / -q.d, s.r, s.r); }
    for (const d of dust) {
      const q = pr(d.p), r = q && d.size * q.k;
      if (!q || q.d < 1.5 || q.x < -r || q.y < -r || q.x > W + r || q.y > H + r) continue;
      s1.globalAlpha = d.o * ramp(dist * d.near * 0.7, dist * (d.near + 0.5), q.d);
      s1.drawImage(d.img, q.x - r, q.y - r, r * 2, r * 2);
    }
    b.globalAlpha = 1; b.drawImage(soft, 0, 0, W, H);
  }

  function paint(now) {
    const t = still() ? 0 : now / 1000;
    cam = camera(bear, tip);
    backdrop();
    c.globalAlpha = 1; c.drawImage(back, 0, 0, W, H); c.lineCap = "round";
    for (const l of lines) {
      const q = l.pts.map(pr), hue = [l.A, l.B].map((s) => coloursOf(s.name).gate[1]), hot = over && (over === l.A.name || over === l.B.name), mine = l.jumps > 0;
      const draw = () => { c.beginPath(); let on = false; for (const p of q) { if (!p) on = false; else { if (on) c.lineTo(p.x, p.y); else c.moveTo(p.x, p.y); on = true; } } c.stroke(); };
      if (q[0] && q[40]) { const g = c.createLinearGradient(q[0].x, q[0].y, q[40].x, q[40].y); g.addColorStop(0.1, l.how === "own" ? "#8ef0b0" : l.how === "spot" ? "#ff8ad8" : hue[0]); g.addColorStop(0.9, l.how === "own" ? "#8ef0b0" : l.how === "spot" ? "#ff8ad8" : hue[1]); c.strokeStyle = g; }
      if (l.how === "own") c.setLineDash([9, 7]);
      for (const [w, o] of mine ? [[13, 0.08], [6.5, 0.18], [2.6, 1]] : [[6, 0.1], [1.7, 0.7]]) { c.lineWidth = w * (hot ? 1.5 : 1); c.globalAlpha = o; draw(); }
      c.setLineDash([]); c.globalAlpha = 1;
      if (mine) for (let i = 0; i < 3; i++) { const k = (t * 0.09 + i / 3) % 1, p = pr(l.pts[Math.floor(k * 40)]); if (p) glow(p, 8, hue[k < 0.5 ? 0 : 1], 0.9); }
      for (const [i, s] of [[0, l.A], [40, l.B]]) if (q[i]) glow(q[i], Math.max(4, Math.min(26, q[i].k * 0.32)), coloursOf(s.name).gate[1], 0.95);
    }
    const close = ramp(26, 10, dist);
    for (const s of [...stars.values()].map((s) => Object.assign(s, { q: pr(s.p) })).filter((s) => s.q).sort((a, b) => b.q.d - a.q.d)) {
      const { q } = s, col = starColour(s.name), known = s.places || s.here || s.planets.length;
      for (const o of s.planets) {
        const at1 = (a) => pr([s.p[0] + Math.cos(a) * o.r, s.p[1] + Math.sin(a) * o.r, s.p[2]]);
        c.strokeStyle = "#6fc6e6"; c.globalAlpha = 0.14 + 0.26 * close; c.lineWidth = 1; c.beginPath();
        for (let i = 0; i <= 48; i++) { const p = at1((i / 48) * TAU); if (p) { if (i) c.lineTo(p.x, p.y); else c.moveTo(p.x, p.y); } }
        c.stroke(); c.globalAlpha = 1;
        const p = at1(o.a), r = p && Math.max(1.6, Math.min(6.5, 0.07 * p.k));
        if (!p) continue;
        const u = Math.atan2(q.y - p.y, q.x - p.x), g = c.createRadialGradient(p.x + Math.cos(u) * r * 0.5, p.y + Math.sin(u) * r * 0.5, 0, p.x, p.y, r * 1.15);
        g.addColorStop(0, "#fff"); g.addColorStop(0.3, o.colour); g.addColorStop(1, "#04101c"); c.fillStyle = g; c.beginPath(); c.arc(p.x, p.y, r, 0, 7); c.fill();
      }
      glow(q, Math.max(known ? 17 : 12, Math.min(34, q.k * (known ? 0.6 : 0.4))), col, known ? 1 : 0.75);
      if (over === s.name) { c.strokeStyle = "#3fe0ff"; c.lineWidth = 1.5; c.beginPath(); c.arc(q.x, q.y, 24, 0, 7); c.stroke(); }
      if (s.here) { c.strokeStyle = "#4dfc8e"; c.lineWidth = 2; c.beginPath(); c.arc(q.x, q.y, 22 + 2.5 * Math.sin(t * 3), 0, 7); c.stroke(); }
      const under = s.here ? "You are here" : s.places ? `${s.places} place${s.places === 1 ? "" : "s"}` : "Uncharted";
      write(s.name, q.x, q.y - Math.max(26, Math.min(56, q.k * 0.4)) - 4, Math.round(16 + 5 * ramp(60, 18, q.d)), "#fff");
      write(under, q.x, q.y + Math.max(26, q.k * 0.36) + 14, 13, s.here ? "#4dfc8e" : "#9db4c8", ramp(5, 20, dist));
    }
  }
  function tick(now) {
    raf = 0;
    if (!active || !el.isConnected) return;
    if (flight) {
      const x = Math.max(0, Math.min(1, (now - flight.t0) / flight.took)), e = ease(x), turn = flight.turn;
      if (turn) [bear, tip] = [0, 1].map((i) => turn[i] + (turn[i + 2] - turn[i]) * e);
      at = mid3(flight.at, flight.to.p, e); dist = flight.dist * (flight.to.d / flight.dist) ** e; dirty = true;
      if (x >= 1) { const then = flight.then; flight = null; then?.(); }
    }
    if (dirty || (now - last >= FRAME && !still() && !document.hidden)) { last = now; dirty = false; if (view) paint(now); }
    if (flight || dirty || !still()) raf = requestAnimationFrame(tick);
  }
  const redraw = () => { dirty = true; if (active) raf ||= requestAnimationFrame(tick); };
  const fly = (to, then, took = 1300, wait = 0, turn = null) => { flight = { to, at, dist, t0: performance.now() + (still() ? 0 : wait), took: still() ? 1 : took, then, turn }; redraw(); };
  const enter = (name) => onEnter(name, { bear, tip, one: (F / dist) * EDGE });
  /** Into a star system, turning as its map is turned (`facing`); it opens on arrival. */
  const go = (name) => { const s = stars.get(name), b = Math.round(bear / TAU) * TAU, [b1, t1] = facing(); if (s) fly({ p: s.p, d: NEAR }, () => enter(name), 1500, 0, [bear, tip, b + Math.atan2(Math.sin(b1), Math.cos(b1)), t1]); };

  function panel() {
    const s = stars.get(over);
    if (!s) { info.hidden = true; return; }
    const to = lines.filter((l) => l.a === s.name || l.b === s.name), jumps = to.reduce((n, l) => n + (l.jumps || 0), 0);
    const rows = [["Places on your map", s.places], ["Planets and moons", s.planets.length], ["Your jumps", jumps], ["Leads to", to.map((l) => (l.a === s.name ? l.b : l.a)).join(", ") || "–"]];
    info.innerHTML = `<h4>${esc(s.name)}</h4><p>${s.here ? "You are here" : s.places ? "Star system" : "Uncharted: nothing on your map yet"}</p><dl>${rows.map(([a, b]) => `<dt>${a}</dt><dd>${esc(b)}</dd>`).join("")}</dl><p>Click to fly in</p>`;
    info.hidden = false;
  }
  function fill() {
    form.querySelector("datalist").innerHTML = [...stars.keys()].map((n) => `<option value="${esc(n)}">`).join("");
    const own = [...lines.filter((l) => l.how === "own").map((l) => [l.a, l.b]), ...[...stars.values()].filter((s) => s.added && !lines.some((l) => l.a === s.name || l.b === s.name)).map((s) => [s.name, ""])];
    form.querySelector("ul").innerHTML = own.map(([a, b]) => `<li><span>${esc(a)}${b ? ` – ${esc(b)}` : ""}</span><button type="button" class="ch-x" data-a="${esc(a)}" data-b="${esc(b)}" aria-label="Remove ${esc(a)} ${esc(b)}">✕</button></li>`).join("");
  }

  const place = (e) => { const b = canvas.getBoundingClientRect(); return { x: ((e.clientX - b.left) / b.width) * W, y: ((e.clientY - b.top) / b.height) * H }; };
  const hit = (e) => { const q = place(e), d = (s) => Math.hypot(s.q.x - q.x, s.q.y - q.y); return [...stars.values()].filter((s) => s.q && d(s) < 34).sort((a, b) => d(a) - d(b))[0]?.name ?? null; };
  const held = new Map();
  let moved = 0, gap = 0;
  canvas.addEventListener("pointerdown", (e) => { canvas.setPointerCapture(e.pointerId); held.set(e.pointerId, { x: e.clientX, y: e.clientY }); if (held.size === 1) moved = 0; gap = 0; });
  canvas.addEventListener("pointermove", (e) => {
    const was = held.get(e.pointerId);
    if (!was) { const h = hit(e); if (h !== over) { over = h; canvas.style.cursor = h ? "pointer" : ""; panel(); redraw(); } return; }
    const dx = e.clientX - was.x, dy = e.clientY - was.y;
    held.set(e.pointerId, { x: e.clientX, y: e.clientY }); moved += Math.abs(dx) + Math.abs(dy);
    if (held.size === 2) { const [a, b] = [...held.values()], d = Math.hypot(a.x - b.x, a.y - b.y); if (gap) api.zoomTo(gap / d); gap = d; return; }
    if (moved < 5) return;
    bear += dx * 0.006; tip = Math.max(0, Math.min(1.5, tip - dy * 0.005)); redraw();
  });
  canvas.addEventListener("pointerup", (e) => { held.delete(e.pointerId); if (moved >= 5) return; const h = hit(e); if (h) go(h); });
  canvas.addEventListener("pointercancel", (e) => held.delete(e.pointerId));
  canvas.addEventListener("pointerleave", () => { if (over && !held.size) { over = null; panel(); redraw(); } });
  el.addEventListener("click", async (e) => {
    const b = e.target.closest("button"), g = b?.dataset.g;
    if (g === "all") fly(whole());
    if (g === "add") { form.hidden = !form.hidden; fill(); if (!form.hidden) form.elements.a.focus(); }
    if (g === "close") form.hidden = true;
    if (b?.dataset.a != null && await ask(`Take ${b.dataset.b ? `the line from ${b.dataset.a} to ${b.dataset.b}` : b.dataset.a} off the map?`, { ok: "Take it off", danger: true })) onRemove(b.dataset.a, b.dataset.b);
  });
  form.addEventListener("submit", async (e) => { e.preventDefault(); if (await onLine(form.elements.a.value, form.elements.b.value)) { form.reset(); fill(); fly(whole()); } });
  function size() {
    const d = Math.min(2, devicePixelRatio || 1), r = canvas.getBoundingClientRect(), b = { w: r.width, h: r.height }; // as chart.js measures: the page may be scaled
    if (!b.w || !b.h) return;
    [W, H] = [b.w, b.h]; F = Math.min(W * 1.05, H * 1.25);
    canvas.width = Math.round(W * d); canvas.height = Math.round(H * d); c.setTransform(d, 0, 0, d, 0, 0);
    const rnd = dice("stars");
    if (!sky.length) sky = Array.from({ length: 900 }, () => { const a = rnd() * TAU, z = rnd() * 2 - 1, r = Math.sqrt(1 - z * z), k = rnd(); return { p: [r * Math.cos(a), r * Math.sin(a), z], r: 0.8 + rnd() ** 6 * 2, o: 0.25 + rnd() * 0.6, c: k > 0.85 ? "#ffe2b4" : k > 0.7 ? "#bcdcff" : "#fff" }; });
    if (view && dist > NEAR * 2 && !flight) ({ p: at, d: dist } = whole());
    redraw();
  }
  new ResizeObserver(size).observe(canvas);

  const api = {
    /** `v`: { systems: [{ name, places, planets: [{ r, a, colour }], here, added }], links: [{ a, b, how, jumps }] },
     *  how: "route", "own" (added by the player) or "spot" (from a jump point's name). */
    draw(v) {
      const k = JSON.stringify(v);
      if (k === key) return;
      const first = !view;
      key = k; view = v; arrange(v); fill(); behind = "";
      if (first) ({ p: at, d: dist } = whole());
      panel(); redraw();
    },
    setActive(x) { if (x === active) return; active = x; if (x) { size(); redraw(); } else { cancelAnimationFrame(raf); raf = 0; flight = over = null; held.clear(); form.hidden = true; panel(); } },
    /** Comes out of a star system to all of them; `how` as for onEnter: on from the map of that system, as big and turned as it was. */
    from(name, how) {
      const s = stars.get(name);
      if (!s) return;
      let turn = null;
      if (how) { bear = how.bear; tip = how.tip; dist = Math.min(LIMIT, (F * EDGE) / how.one); const b = Math.round(bear / TAU) * TAU; turn = [bear, tip, b + 0.35, 0.95]; } else dist = NEAR;
      at = s.p;
      fly(whole(), null, 1700, 450, turn);
    },
    /** Flies into a star system by its name; false: it isn't here. */
    go: (name) => stars.has(name) && (go(name), true),
    zoom(by) { if (!by) { fly(whole()); return; } api.zoomTo(by > 0 ? 0.7 : 1.4); },
    /** `times` as far away; `e`: the pointer, towards the system near it. */
    zoomTo(times, e) {
      flight = null;
      const to = e && times < 1 ? hit(e) : null, near = (q) => Math.hypot(q.x - W / 2, q.y - H / 2), s = stars.get(to) ?? (times < 1 && dist < 24 ? [...stars.values()].filter((o) => o.q).sort((a, b) => near(a.q) - near(b.q))[0] : null);
      dist = Math.min(LIMIT, dist * times);
      if (s) at = mid3(at, s.p, Math.min(1, (1 - times) * 1.7));
      else if (times > 1 && dist > 20) at = mid3(at, middle(), 0.18);
      if (dist < NEAR && s) { dist = NEAR; at = s.p; redraw(); enter(s.name); return; }
      dist = Math.max(NEAR, dist);
      redraw();
    },
  };
  return api;
}
