// Live terrain: the ground rises under your ship while you fly low, all in blue: brighter the less there is
// between it and your ship's height, fainter the further away. The game tells only the
// height straight below the ship, so each pass measures a line; the ground beside it is worked out from
// the heights around, and passes next to each other join into hills. It needs no position: the way comes
// from heading and speed. Where the app knows your place, ground from earlier flights shows too.
// The scan (light curtain, waves, ground that builds itself up) is only a look: it measures nothing more.
// `colours`: instead of blue, bare ground in the colours of the planet's world and water: where the player said
// so on the Exploration map, else where it is about as low as the sea.
// `side`: the heights you flew over, seen from the side: "" small in a corner, "big" under the 3D view, "only" without
// it (the least work of all), "off".
// `light` leaves the scan out and draws fewer, bigger pieces of ground less often, for the least work beside the game.
import { heatColour, soilOf } from "../trip/heights.js";
import { worldOf } from "../trip/ground.js";

const FINE = 0.16, COARSE = 0.24, REACH = 1.7, KEEP = 24; // km: a piece of ground, how far a height counts, how far away ground is dropped
const HIGH = 2500, CAN = 3000; // metres over the ground: up to here it shows; it stays until here
const POWER = 3; // how much more the nearest height counts: hills reach out to the sides of the way
const NET = 1, GRAVE = 9000;

const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
const mix = (a, b, t) => a + (b - a) * t;

/** Low over the ground, by a telemetry frame: { up, ground, v, dir } or null. */
export function lowFlight(f, limit = HIGH) {
  const s = f?.vehicle?.state, i = s?.flight?.instruments, qt = s?.quantum_travel;
  if (!i || i.altitude == null || i.heading == null || !(i.radar_altitude > 0) || i.radar_altitude > limit || qt?.state === "QUANTUM_TRAVEL_STATE_TRAVELING") return null;
  // Far from the ground the game may not have it loaded: then it measures down to height 0.
  if (Math.abs(i.altitude - i.radar_altitude) < 60 && i.radar_altitude > 1000) return null;
  const v = i.speed ?? 0, climb = i.vertical_speed_indicator ?? 0;
  return { up: i.radar_altitude, ground: i.altitude - i.radar_altitude, v: v > 2500 ? 0 : Math.sqrt(Math.max(0, v * v - climb * climb)), dir: (i.heading * Math.PI) / 180 };
}

/** The ground around the ship, in kilometres east and north of where the flight began. */
export function makeGround(CELL = FINE) {
  const cells = new Map(), points = [];
  /** A height in metres at x, y; `now`: 0 for ground from before, which doesn't rise again. */
  function add(x, y, h, now = 0) {
    points.push({ x, y, h, own: now > 0 });
    const rim = REACH + 1.5 * CELL, n = Math.ceil(rim / CELL), ci = Math.round(x / CELL), cj = Math.round(y / CELL);
    for (let j = cj - n; j <= cj + n; j++) for (let i = ci - n; i <= ci + n; i++) {
      const d = Math.hypot(i * CELL - x, j * CELL - y);
      if (d > rim) continue; // a little further than it shows, so it fades out evenly all around
      const k = `${i},${j}`, w = 1 / (d * d + 0.02) ** POWER;
      let c = cells.get(k);
      if (!c) cells.set(k, (c = { i, j, w: 0, sum: 0, near: 9, born: now, at: null }));
      c.w += w; c.sum += w * h; c.near = Math.min(c.near, d);
    }
  }
  return {
    cells, points, add,
    get: (i, j) => cells.get(`${i},${j}`),
    /** Metres at a place, or null where nothing is known. */
    at(x, y) { const c = cells.get(`${Math.round(x / CELL)},${Math.round(y / CELL)}`); return c ? c.sum / c.w : null; },
    drop(x, y) {
      for (const [k, c] of cells) if (Math.hypot(c.i * CELL - x, c.j * CELL - y) > KEEP) cells.delete(k);
      if (points.length > 4000) points.splice(0, points.length - 4000);
    },
    clear() { cells.clear(); points.length = 0; },
  };
}

const BLUES = [[8, 26, 66], [14, 62, 128], [26, 108, 190], [58, 160, 232], [146, 216, 255]];
// Shade turns it a deeper blue, not grey.
function blue(t, light) {
  const x = clamp(t, 0, 0.999) * (BLUES.length - 1), i = Math.floor(x), k = x - i;
  return BLUES[i].map((v, n) => Math.round(Math.min(255, mix(v, BLUES[i + 1][n], k) * light ** [1.6, 1.2, 0.6][n])));
}

const WATER = [[10, 70, 134], [34, 130, 206]];
const smooth = (a, b, v) => { const t = clamp((v - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };
/** How much of a place is water, 0 to 1. `marks`: [x, y, radius, kind, way to the water, level of the water] in km and
 *  metres, later ones on top; `h`: metres over the sea: ground that stands out of its water is land. */
export function waterShare(marks, x, y, h) {
  let wet = 0, sure = 0;
  for (const [mx, my, r, kind, , , level] of marks) {
    const a = clamp((1 - Math.hypot(x - mx, y - my) / r) / 0.3, 0, 1);
    if (!a) continue;
    let v = kind === "water" ? (level == null ? 1 : smooth(level + 14, level + 8, h)) : 0;
    if (kind === "shore") {
      // One coast through all beaches, as on the map (outAt in ground.js).
      let sum = 0, all = 0;
      for (const [sx, sy, sr, k, ux, uy] of marks) { if (k !== "shore") continue; const dx = x - sx, dy = y - sy, w = 1 / (dx * dx + dy * dy + (sr * 0.02) ** 2) ** 2; sum += w * (dx * ux + dy * uy); all += w; }
      v = clamp(sum / all / 0.16 + 0.5, 0, 1) * (h > 8 ? 0 : 1);
    }
    wet = wet * (1 - a) + v * a * (kind ? 1 : 0); sure = sure * (1 - a) + (kind ? a : 0);
  }
  return wet + (1 - sure) * smooth(7, 2.5, h) * smooth(-25, -14, h);
}

/** The way flown as `n` even steps from distance `from` to `to` (km), rounded over about `soft` steps to each side.
 *  `track`: [{ d, h, a, wet }] by distance. Returns [{ h, a, wet }]: a slope is no water, however low it lies. */
export function evenGround(track, from, to, n, soft) {
  const out = [], step = (to - from) / (n - 1);
  for (let i = 0, k = 0; i < n; i++) {
    const d = from + i * step;
    while (k < track.length - 2 && track[k + 1].d < d) k++;
    const p = track[k], q = track[k + 1] ?? p, t = q.d > p.d ? clamp((d - p.d) / (q.d - p.d), 0, 1) : 0;
    out.push({ h: mix(p.h, q.h, t), a: mix(p.a, q.a, t), wet: mix(p.wet ?? 0, q.wet ?? 0, t) });
  }
  const round = (key, w) => { for (let pass = 0; pass < 3; pass++) { const v = out.map((o) => o[key]); for (let i = 0; i < n; i++) { const m = Math.min(w, i, n - 1 - i); let sum = 0; for (let j = i - m; j <= i + m; j++) sum += v[j]; out[i][key] = sum / (2 * m + 1); } } };
  round("h", soft); round("a", soft);
  for (let i = 0; i < n; i++) { const a = Math.max(0, i - 2), b = Math.min(n - 1, i + 2); out[i].wet *= smooth(0.12, 0.04, Math.abs(out[b].h - out[a].h) / (Math.max(1e-6, (b - a) * step) * 1000)); }
  round("wet", soft);
  return out;
}

export function mountFlyover(panel, { preview = false, everywhere = false, light = false, colours = false, side = "" } = {}) {
  const CELL = light ? COARSE : FINE, PAUSE = light ? 97 : 30; // ms between two pictures
  panel.innerHTML = `<canvas class="fly-c"></canvas><div class="fly-t"><b>Live terrain</b><i data-fly="state"></i></div>
    <dl class="fly-r"><dt>Above the ground</dt><dd data-fly="up">–</dd><dt>Ground above sea level</dt><dd data-fly="ground">–</dd>${colours ? `<dt>Below you</dt><dd data-fly="kind">–</dd>` : ""}<dt>Speed</dt><dd data-fly="speed">–</dd></dl>
    ${side === "off" ? "" : `<canvas class="fly-p" role="img" aria-label="The ground you flew over, from the side"></canvas>`}<p class="fly-w" data-fly="way"></p><footer class="fly-f"><span data-fly="flown"></span><span data-fly="saved"></span></footer>`;
  if (["big", "only"].includes(side)) panel.classList.add(`side-${side}`);
  const canvas = panel.querySelector("canvas"), c = canvas.getContext("2d");
  const put = (k, t) => { const e = panel.querySelector(`[data-fly="${k}"]`); if (e.textContent !== t) e.textContent = t; };
  const land = makeGround(CELL);
  let marks = [], told = 0, soil = soilOf(""); // what the player said is water or land, and a number for each time it came
  let way = null; // the waypoint: { name, x, y } in km like the ground; no x where the app has no recent position
  let W = 0, H = 0, ship = null, x = 0, y = 0, flown = 0, since = 9, heights = 0, last = 0, body = null, started = 0;
  let sum = 0, frames = 0; // heights read since the last measured point
  let track = []; // the heights straight below the way, for the side view
  let turn = null, base = null, times = 1, high = 0.6, place = null, timer = 0, drawnAt = 0;

  function begin(now) { land.clear(); track = []; sum = frames = 0; x = y = flown = 0; since = 9; heights = 0; started = Date.now(); base = null; turn = null; place = null; last = now; asked = 0; waves = []; tags = []; marks = []; way = null; told++; }
  /** Moves the ship on and measures; `now` in ms. */
  function update(low, where, now) {
    if (!ship || now - last > 15_000 || (where && body && where !== body)) begin(now);
    if (where) body = where;
    const dt = clamp((now - last) / 1000, 0, 2), d = (low.v * dt) / 1000;
    last = now; ship = low;
    x += d * Math.sin(low.dir); y += d * Math.cos(low.dir); flown += d; since += d;
    // The side view keeps its own, finer line: every 40 m, for the last 13 km.
    if (!track.length || flown - track.at(-1).d >= 0.04) { track.push({ x, y, d: flown, h: low.ground, a: low.ground + low.up }); if (flown - track[0].d > 14) track = track.filter((m) => flown - m.d < 13); }
    // Often enough for a smooth ground, seldom enough for a light one.
    sum += low.ground; frames++;
    if (since >= (light ? 0.16 : 0.1)) {
      // The middle of all heights since the last one: one odd reading makes no spike.
      since = 0; heights++;
      land.add(x, y, sum / frames, now); sum = frames = 0;
      if (heights % 40 === 0) land.drop(x, y);
    }
  }
  // Ground from earlier flights and whether this one goes on the map.
  let asked = 0, zero = 0; // the player's sea level, on the game's scale
  // Scan: a wave runs out over the ground every few seconds, from where the ship was.
  const EVERY = 3000, FAR = 11; let waves = [], waveAt = -1e9, tags = [];
  async function ask(now) {
    if (preview || now - asked < 10_000) return;
    asked = now;
    try {
      const flight = started, r = await (await fetch(`/api/nav/around?before=${flight}`)).json();
      if (flight !== started) return;
      const first = !place?.known && r.known;
      place = r; zero = r.zero ?? 0;
      way = r.way && { name: r.way.name, ...(r.way.e == null ? {} : { x: x + r.way.e / 1000, y: y + r.way.n / 1000 }) };
      if (colours) { marks = (r.marks ?? []).map(([e, n, m, ...rest]) => [x + e / 1000, y + n / 1000, m / 1000, ...rest]); told++; soil = soilOf(worldOf(r.body, r.world)); }
      if (first) for (const [e, n, h] of r.ground) land.add(x + e / 1000, y + n / 1000, h);
    } catch { /* app restarting */ }
  }

  /** The colour of a piece of ground: `t` for the blue look, 0 to 1; `h`: metres over the sea. */
  function tint(t, light, l, h) {
    if (!colours) return blue(t, light);
    if (l.told !== told || l.old !== Math.round(h)) { l.told = told; l.old = Math.round(h); l.wet = waterShare(marks, l.i * CELL, l.j * CELL, h); }
    const wet = l.wet, dry = heatColour(0.12 + 0.88 * (Math.max(0, h) / Math.max(400, rise)) ** 0.8, soil), dim = mix(0.35, 1, l.see);
    // Water lies flat and shimmers a little; ground takes the light of its slope.
    const glint = calm ? 0.35 : 0.35 + 0.25 * Math.sin(l.i * CELL * 2.2 + l.j * CELL * 3.1 + drawnAt / 900);
    return dry.map((v, k) => Math.round(Math.min(255, mix(v * light * 1.12, mix(WATER[0][k], WATER[1][k], glint), wet) * dim)));
  }
  let grid = []; // the pieces in view by place, for this picture
  const calm = light; let rise = 400; // the highest ground in view, over the sea

  function draw(now) {
    const b = canvas.getBoundingClientRect(), D = Math.min(light ? 1 : 1.25, devicePixelRatio || 1);
    if (!b.width || !ship) return;
    W = canvas.clientWidth; H = canvas.clientHeight;
    if (canvas.width !== Math.round(W * D) || canvas.height !== Math.round(H * D)) { canvas.width = Math.round(W * D); canvas.height = Math.round(H * D); }
    c.setTransform(D, 0, 0, D, 0, 0); c.clearRect(0, 0, W, H);
    const dt = clamp((now - drawnAt) / 1000, 0, 0.5), ease = (a, to, s) => mix(a, to, 1 - Math.exp(-dt / s)); drawnAt = now;
    // Between two frames of the game the ship flies on.
    const on = (ship.v * clamp((now - last) / 1000, 0, 0.4)) / 1000, px = x + on * Math.sin(ship.dir), py = y + on * Math.cos(ship.dir);
    const off = turn == null ? 0 : ((((ship.dir - turn + Math.PI) % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI)) - Math.PI;
    turn = turn == null ? ship.dir : turn + off * (1 - Math.exp(-dt / 0.9));
    const seen = [];
    let low = Infinity, top = -Infinity;
    for (const l of land.cells.values()) { const d = Math.hypot(l.i * CELL - px, l.j * CELL - py); if (d > 14) continue; seen.push(l); const h = l.sum / l.w; if (h < low) low = h; if (h > top) top = h; }
    if (!seen.length) return;
    // Hills stand out: heights are drawn up to 5 times bigger, never smaller than real below 2 km.
    rise = top - zero;
    const span = Math.max(60, top - low), want = clamp(1900 / span, 0.8, 5);
    base = base == null ? low : ease(base, low, 1.5); times = started && drawnAt - last < 1e6 ? ease(times, want, 1.5) : want;
    const Z = (h) => ((h - base) * times) / 1000;
    const here = land.at(px, py) ?? ship.ground, alt = ship.ground + ship.up;
    high = ease(high, Z(here) + clamp((ship.up * times) / 1000, 0.45, 1.5), 0.35);

    if (!light && now - waveAt > EVERY) { waveAt = now; waves.push({ x: px, y: py, t: now }); }
    waves = waves.filter((v) => now - v.t < 4200);
    for (const v of waves) { const k = (now - v.t) / 4200; v.r = 0.2 + FAR * k ** 0.8; v.a = clamp(1.25 * (1 - k), 0, 1) ** 1.3; }
    const wave = (a, b) => { if (!waves.length) return [0, 0]; let f = 0, t = 0; for (const v of waves) { const d = v.r - Math.hypot(a - v.x, b - v.y); f = Math.max(f, v.a * Math.exp(-((d / 0.2) ** 2))); if (d > 0) t = Math.max(t, v.a * Math.exp(-d / 1.1)); } return [f, t]; };

    // The camera: behind the ship, a bit to the side, and above.
    const look = turn - 0.36, sa = Math.sin(look), ca = Math.cos(look), up = Math.max(4.6, 3.6 + high), cx = px - sa * 7.2, cy = py - ca * 7.2, tip = Math.atan2(up - high * 0.75, 7.6), sp = Math.sin(tip), cp = Math.cos(tip), size = Math.min(W * 0.92, H * 1.3);
    const P = (a, b, z) => { const dx = a - cx, dy = b - cy, dz = z - up, X = dx * ca - dy * sa, Y = dx * sa + dy * ca, F = Y * cp - dz * sp; return F > 0.5 ? { x: W / 2 + (X / F) * size, y: H * 0.53 - ((Y * sp + dz * cp) / F) * size, f: F } : null; };

    // The net: ground nobody has measured yet.
    c.lineWidth = 1;
    const gx = Math.round(px / NET), gy = Math.round(py / NET);
    for (let i = -14; i <= 14; i++) for (let j = -14; j < 14; j++) for (const [p, q] of [[P((gx + i) * NET, (gy + j) * NET, 0), P((gx + i) * NET, (gy + j + 1) * NET, 0)], [P((gx + j) * NET, (gy + i) * NET, 0), P((gx + j + 1) * NET, (gy + i) * NET, 0)]]) {
      if (!p || !q) continue;
      const [wf, wt] = wave((gx + i) * NET, (gy + j) * NET), a = (0.3 + 0.3 * wt) * clamp(1 - p.f / 19, 0, 1);
      if (a <= 0.01) continue;
      c.strokeStyle = `rgba(70,170,235,${a.toFixed(2)})`; c.beginPath(); c.moveTo(p.x, p.y); c.lineTo(q.x, q.y); c.stroke();
    }
    // The ground, far pieces first.
    for (const l of seen) {
      const k = l.born && !light ? clamp((now - l.born - l.near * 520) / 1500, 0, 1) : 1, edge = clamp((REACH - l.near) / 0.6, 0, 1);
      l.z = Z(l.sum / l.w) * (1 - (1 - k) ** 3); l.z -= Math.min(l.z, 0.22) * (1 - clamp(edge * 1.5, 0, 1)); // the edge bends down a little: nobody knows how it goes on, so no walls
      l.k = k; l.see = edge; l.new = l.born && !light ? clamp(1 - (now - l.born - l.near * 520) / 2600, 0, 1) : 0; [l.wf, l.wt] = wave(l.i * CELL, l.j * CELL); l.z += 0.07 * l.wf * edge; l.at = now;
      l.p = P(l.i * CELL, l.j * CELL, l.z);
    }
    seen.sort((a, b2) => (b2.p?.f ?? 0) - (a.p?.f ?? 0));
    const step = [25, 50, 100, 200, 500, 1000].find((s) => span / s <= 12) ?? 1000;
    // The slope at every point from its neighbours, so light and shape run on from piece to piece.
    const M = Math.ceil(14 / CELL) + 2, n1 = 2 * M + 1, i0 = Math.round(px / CELL) - M, j0 = Math.round(py / CELL) - M;
    if (grid.length !== n1 * n1) grid = new Array(n1 * n1); grid.fill(undefined);
    for (const l of seen) grid[(l.j - j0) * n1 + l.i - i0] = l;
    const cell = (i, j) => grid[(j - j0) * n1 + i - i0], slope = (a, l, b) => (a && b ? (b.z - a.z) / 2 : b ? b.z - l.z : a ? l.z - a.z : 0);
    for (const l of seen) {
      l.gx = slope(cell(l.i - 1, l.j), l, cell(l.i + 1, l.j)); l.gy = slope(cell(l.i, l.j - 1), l, cell(l.i, l.j + 1));
      l.h = l.sum / l.w; l.a0 = l.p ? l.see * clamp(1.6 - l.p.f / 16, 0, 1) : 0; l.a4 = l.a0 * clamp((l.k - 0.45) / 0.5, 0, 1);
      const lit = clamp(1 - (l.gx * 0.5 + l.gy * 0.28) / CELL, 0.5, mix(0.5, 1.22, l.see)), glow = l.new * 0.5 + l.wf * 2.2 + l.wt * 0.15, col = tint((0.06 + 0.86 * (l.h - low) / Math.max(150, alt - low)) * mix(0.15, 1, l.see), lit, l, l.h - zero);
      l.r = col[0] + glow * 40; l.g = col[1] + glow * 60; l.b = col[2] + glow * 50;
    }
    const bent = (a, ga, b, gb, t) => { const u = 1 - t; return a * u * u * (1 + 2 * t) + b * t * t * (3 - 2 * t) + ga * t * u * u - gb * t * t * u; }, last4 = (v) => Math.min(255, Math.round(v));
    for (const l of seen) {
      const e = cell(l.i + 1, l.j), n = cell(l.i, l.j + 1), o = cell(l.i + 1, l.j + 1);
      if (!e || !n || !o || !l.p || !e.p || !n.p || !o.p || l.k <= 0) continue;
      if (Math.max(l.p.x, e.p.x, n.p.x, o.p.x) < 0 || Math.min(l.p.x, e.p.x, n.p.x, o.p.x) > W || Math.min(l.p.y, e.p.y, n.p.y, o.p.y) > H) continue;
      const four = l.a4 + e.a4 + n.a4 + o.a4, all = (u, v, k) => (l[k] * (1 - u) + e[k] * u) * (1 - v) + (n[k] * (1 - u) + o[k] * u) * v;
      if (four > 0.04) {
        // Big pieces are cut into smaller ones, bent between their corners, where the ground or its colour changes.
        const t1 = l.r + l.g + l.b, t2 = e.r + e.g + e.b, t3 = n.r + n.g + n.b, t4 = o.r + o.g + o.b, even = Math.max(t1, t2, t3, t4) - Math.min(t1, t2, t3, t4) < 16 && Math.max(l.a4, e.a4, n.a4, o.a4) - Math.min(l.a4, e.a4, n.a4, o.a4) < 0.05;
        const big = (CELL / l.p.f) * size, S = even ? 1 : big > (light ? 30 : 20) ? 3 : big > (light ? 11 : 6) ? 2 : 1, q = [];
        for (let v = 0; v <= S; v++) for (let u = 0; u <= S; u++) {
          const x1 = u / S, y1 = v / S;
          q.push(!(u % S) && !(v % S) ? (v ? (u ? o : n) : u ? e : l).p : P((l.i + x1) * CELL, (l.j + y1) * CELL, bent(bent(l.z, l.gx, e.z, e.gx, x1), mix(l.gy, e.gy, x1), bent(n.z, n.gx, o.z, o.gx, x1), mix(n.gy, o.gy, x1), y1)));
        }
        for (let v = S - 1; v >= 0; v--) for (let u = 0; u < S; u++) {
          const m = v * (S + 1) + u, A = q[m], B = q[m + 1], C = q[m + S + 2], E = q[m + S + 1], x1 = (u + 0.5) / S, y1 = (v + 0.5) / S, al = all(x1, y1, "a4");
          if (!A || !B || !C || !E || al < 0.01) continue;
          c.fillStyle = c.strokeStyle = `rgba(${last4(all(x1, y1, "r"))},${last4(all(x1, y1, "g"))},${last4(all(x1, y1, "b"))},${al.toFixed(2)})`;
          c.lineWidth = 0.7; c.beginPath(); c.moveTo(A.x, A.y); c.lineTo(B.x, B.y); c.lineTo(C.x, C.y); c.lineTo(E.x, E.y); c.closePath(); c.fill(); if (al > 0.97) c.stroke();
        }
      }
      // First points, then a net, then solid ground; the net shines up again as a wave passes.
      const net = light ? 0 : Math.max(clamp(l.k * 3, 0, 1) * (1 - clamp((l.k - 0.6) / 0.4, 0, 1)) * 0.85, l.wt * 0.5, l.wf * 0.8);
      if (net > 0.04) { c.strokeStyle = `rgba(${l.wf > 0.4 ? "225,250,255" : "120,215,255"},${(net * l.a0).toFixed(2)})`; c.lineWidth = 0.6 + l.wf * 0.8; c.beginPath(); c.moveTo(e.p.x, e.p.y); c.lineTo(l.p.x, l.p.y); c.lineTo(n.p.x, n.p.y); c.stroke(); }
      if (l.k < 0.75) { c.fillStyle = `rgba(215,246,255,${(l.a0 * (1 - l.k)).toFixed(2)})`; const d = 0.5 + 9 / l.p.f; c.fillRect(l.p.x - d / 2, l.p.y - d / 2, d, d); }
      // Lines of the same height, through the piece from side to side.
      if (four > 2 && !(colours && l.wet > 0.5)) {
        const lo4 = Math.min(l.h, e.h, n.h, o.h), hi4 = Math.max(l.h, e.h, n.h, o.h);
        for (let v = Math.ceil(lo4 / step) * step; v < hi4; v += step) {
          const cut = []; for (const [a, b3] of [[l, e], [e, o], [o, n], [n, l]]) if ((a.h < v) !== (b3.h < v)) { const t = (v - a.h) / (b3.h - a.h); cut.push(mix(a.p.x, b3.p.x, t), mix(a.p.y, b3.p.y, t)); }
          if (cut.length < 4) continue;
          c.strokeStyle = `rgba(210,246,255,${(0.42 * Math.min(1, four / 4)).toFixed(2)})`; c.lineWidth = 0.9; c.beginPath(); c.moveTo(cut[0], cut[1]); c.lineTo(cut[2], cut[3]); if (cut.length > 4) { c.moveTo(cut[4], cut[5]); c.lineTo(cut[6], cut[7]); } c.stroke();
        }
      }
    }
    // Where it was measured on this flight.
    c.fillStyle = "rgba(235,252,255,.95)";
    for (const m of land.points.slice(-150)) { if (!m.own || Math.hypot(m.x - px, m.y - py) > 9) continue; const p = P(m.x, m.y, Z(land.at(m.x, m.y) ?? m.h) + 0.04); if (p) { c.beginPath(); c.arc(p.x, p.y, 0.5 + 10 / p.f, 0, 7); c.fill(); } }
    if (!light) scan(px, py, high, now, P);
    if (way?.x != null) pointer(px, py, here, Z, P);
    // The ship, our own simple arrow, with the beam that measures.
    const s = P(px, py, high), foot = P(px, py, Z(here)), wide = 1.15, l1 = P(px - Math.cos(ship.dir) * wide, py + Math.sin(ship.dir) * wide, Z(here)), l2 = P(px + Math.cos(ship.dir) * wide, py - Math.sin(ship.dir) * wide, Z(here));
    if (!s || !foot || !l1 || !l2) return;
    const beam = c.createLinearGradient(0, s.y, 0, foot.y + 1); beam.addColorStop(0, "rgba(120,215,255,.42)"); beam.addColorStop(1, "rgba(120,215,255,.05)");
    if (light) { c.fillStyle = beam; c.beginPath(); c.moveTo(s.x, s.y); c.lineTo(l1.x, l1.y); c.lineTo(l2.x, l2.y); c.fill(); }
    c.setLineDash([4, 4]); c.strokeStyle = "#e6fbff"; c.lineWidth = 1.2; c.beginPath(); c.moveTo(s.x, s.y); c.lineTo(foot.x, foot.y); c.stroke(); c.setLineDash([]);
    const at = (f, r, u) => P(px + f * Math.sin(ship.dir) + r * Math.cos(ship.dir), py + f * Math.cos(ship.dir) - r * Math.sin(ship.dir), high + u), fill = (list, col) => { if (list.some((p) => !p)) return; c.fillStyle = col; c.beginPath(); list.forEach((p, i) => (i ? c.lineTo(p.x, p.y) : c.moveTo(p.x, p.y))); c.closePath(); c.fill(); c.strokeStyle = "#f2fdff"; c.lineWidth = 0.9; c.stroke(); };
    const nose = at(0.72, 0, 0), left = at(-0.46, -0.54, 0), right = at(-0.46, 0.54, 0), back = at(-0.24, 0, 0), fin = at(-0.3, 0, 0.2);
    if (!light) { c.shadowColor = "#3fb8ff"; c.shadowBlur = 12; } fill([nose, left, back], "#2a7fb8"); fill([nose, right, back], "#1c5f92"); c.shadowBlur = 0; fill([nose, left, fin], "#a5e8ff"); fill([nose, right, fin], "#58b8e6");
  }
  // What makes it look like a scanner, over the drawn ground.
  function scan(px, py, high, now, P) {
    c.globalCompositeOperation = "lighter";
    const cz = (i, j) => { const l = land.get(i, j); return l && l.at === now ? l.z * clamp(l.see * 3, 0, 1) : 0; };
    const top3 = (a, b) => { const u = a / CELL, v = b / CELL, i = Math.floor(u), j = Math.floor(v), f = u - i, q = v - j; return mix(mix(cz(i, j), cz(i + 1, j), f), mix(cz(i, j + 1), cz(i + 1, j + 1), f), q) + 0.03; };
    const path = (list, col, w) => { c.strokeStyle = col; c.lineWidth = w; c.beginPath(); let on = false; for (const q of list) { if (!q) { on = false; continue; } on ? c.lineTo(q.x, q.y) : c.moveTo(q.x, q.y); on = true; } c.stroke(); };
    for (const v of waves) {
      const ring = []; for (let i = 0; i <= 150; i++) { const g = (i / 150) * 2 * Math.PI, a = v.x + v.r * Math.sin(g), b = v.y + v.r * Math.cos(g); ring.push(P(a, b, top3(a, b))); }
      path(ring, `rgba(70,175,255,${(0.2 * v.a).toFixed(2)})`, 6); path(ring, `rgba(190,240,255,${(0.6 * v.a).toFixed(2)})`, 1.1);
    }
    // Turning marks on the ground below the ship.
    for (const [rad, way, n2, part] of [[0.62, 1, 3, 0.62], [0.82, -1.6, 12, 0.3]]) for (let i = 0; i < n2; i++) {
      const arc = []; for (let j = 0; j <= 10; j++) { const g = (now / 1000) * way * 0.8 + ((i + (j / 10) * part) / n2) * 2 * Math.PI, a = px + rad * Math.sin(g), b = py + rad * Math.cos(g); arc.push(P(a, b, top3(a, b) + 0.03)); }
      path(arc, "rgba(170,232,255,.7)", 1.3);
    }
    // A curtain of light that runs over the ground below, to and fro along the way.
    const sx = Math.sin(ship.dir), sy = Math.cos(ship.dir), S0 = P(px, py, high);
    for (let i = 9; i >= 0; i--) {
      const ph = ((now - i * 38) / 1000) * 2.6, f = 0.75 * Math.sin(ph), line = [];
      for (let j = -14; j <= 14; j++) { const q = (j / 14) * 1.35, a = px + f * sx + q * sy, b = py + f * sy - q * sx; line.push(P(a, b, top3(a, b) + 0.02)); }
      const al = (1 - i / 10) ** 2;
      path(line, `rgba(90,195,255,${(0.35 * al).toFixed(2)})`, i ? 1 : 5);
      if (!i && S0) {
        path(line, "rgba(240,253,255,.95)", 1.5);
        const ok = line.filter(Boolean), gr = c.createLinearGradient(0, S0.y, 0, Math.max(...ok.map((q) => q.y)) + 1); gr.addColorStop(0, "rgba(130,220,255,.34)"); gr.addColorStop(1, "rgba(80,180,255,.05)");
        c.fillStyle = gr; c.beginPath(); c.moveTo(S0.x, S0.y); for (const q of ok) c.lineTo(q.x, q.y); c.fill();
        for (let j = 0; j <= 28; j += 4) if (line[j]) path([S0, line[j]], "rgba(140,220,255,.16)", 0.7);
        // Sparks that climb the light.
        for (let j = 0; j < 16; j++) { const q = line[(j * 11) % 29], u = ((now / 900 + j * 0.37) % 1); if (q) { c.fillStyle = `rgba(215,246,255,${(0.75 * (1 - u)).toFixed(2)})`; c.fillRect(mix(q.x, S0.x, u) - 0.8, mix(q.y, S0.y, u) - 0.8, 1.7, 1.7); } }
      }
    }
    c.globalCompositeOperation = "source-over";
    // Tops the scan has just passed get their height written, for a few seconds.
    const own = land.points.slice(-160).filter((m) => m.own), m1 = own.at(-4);
    if (m1 && !m1.told && own.length > 7 && own.slice(-7).every((m) => m.h <= m1.h) && m1.h - Math.min(...own.slice(-7).map((m) => m.h)) > 40 && !(tags.length && Math.abs(tags.at(-1).h - m1.h) < 40)) { m1.told = true; tags.push({ x: m1.x, y: m1.y, h: m1.h, t: now }); }
    tags = tags.filter((g) => now - g.t < 6500);
    c.font = "600 11px 'Rajdhani', 'Segoe UI', sans-serif"; c.textBaseline = "middle";
    for (const g of tags) {
      const u = (now - g.t) / 1000, p = P(g.x, g.y, top3(g.x, g.y)); if (!p || p.x < 100 || p.x > W - 90 || p.y > H - 30) continue;
      const a = clamp(6.5 - u, 0, 1), k = clamp(u / 0.35, 0, 1), ex = p.x - 26 * k, ey = p.y - 34 * k; c.globalAlpha = a;
      path([p, { x: ex, y: ey }, { x: ex - 58 * clamp((u - 0.3) / 0.3, 0, 1), y: ey }], "rgba(190,240,255,.9)", 1);
      c.strokeStyle = "#dff8ff"; c.strokeRect(p.x - 3, p.y - 3, 6, 6);
      const word = `▲ ${Math.round(g.h - zero).toLocaleString("en")} m`.slice(0, Math.floor(u * 22)); c.shadowColor = "#000"; c.shadowBlur = 4; c.fillStyle = "#f2fdff"; c.fillText(word, ex - 56, ey - 8); c.shadowBlur = 0; c.globalAlpha = 1;
    }
  }
  /** The way to the waypoint: an arrow on the ground beside the ship, and a flag on the place itself when it is near. */
  function pointer(px, py, here, Z, P) {
    const dx = way.x - px, dy = way.y - py, far = Math.hypot(dx, dy);
    if (far < 0.05) return;
    const ux = dx / far, uy = dy / far, at = (f, s) => P(px + ux * f - uy * s, py + uy * f + ux * s, Z(here) + 0.05), end = Math.min(2.5, Math.max(1.7, far));
    const shape = (list, fill, line) => { if (list.some((p) => !p)) return; c.beginPath(); list.forEach((p, i) => (i ? c.lineTo(p.x, p.y) : c.moveTo(p.x, p.y))); c.closePath(); c.fillStyle = fill; c.fill(); c.strokeStyle = line; c.lineWidth = 1.2; c.stroke(); };
    shape([at(end, 0), at(end - 0.62, 0.4), at(end - 0.44, 0), at(end - 0.62, -0.4)], "rgba(255,200,90,.92)", "rgba(40,24,0,.8)");
    for (const f of [end - 0.95, end - 1.25]) shape([at(f, 0), at(f - 0.2, 0.2), at(f - 0.12, 0), at(f - 0.2, -0.2)], "rgba(255,200,90,.6)", "rgba(40,24,0,.5)");
    if (far > 12) return;
    const foot = P(way.x, way.y, Z(land.at(way.x, way.y) ?? ship.ground)); if (!foot) return;
    const h = 14 + 150 / foot.f, w = h * 0.42;
    c.strokeStyle = "#ffd98a"; c.lineWidth = 1.6; c.beginPath(); c.moveTo(foot.x, foot.y); c.lineTo(foot.x, foot.y - h); c.stroke();
    c.fillStyle = "#ffc85a"; c.beginPath(); c.moveTo(foot.x, foot.y - h); c.lineTo(foot.x + w, foot.y - h * 0.82); c.lineTo(foot.x, foot.y - h * 0.62); c.fill();
  }
  /** "◎ Peak · 12.4 km · turn 35° left". */
  function wayWords() {
    if (!way) return "";
    if (way.x == null) return `◎ ${way.name} · /showlocation shows the way`;
    const dx = way.x - x, dy = way.y - y, far = Math.hypot(dx, dy), off = Math.round((((Math.atan2(dx, dy) - ship.dir) * 180 / Math.PI + 540) % 360 + 360) % 360 - 180);
    const m = far >= 100 ? `${Math.round(far).toLocaleString("en")} km` : far >= 1 ? `${far.toFixed(1)} km` : `${Math.round(far * 100) * 10} m`;
    return `◎ ${way.name} · ${m}${far < 0.3 ? " · you're there" : Math.abs(off) < 6 ? " · straight ahead" : ` · turn ${Math.abs(off)}° ${off > 0 ? "right" : "left"}`}`;
  }
  // The last kilometres from the side: the ground, and the ship over it.
  const pc = panel.querySelector(".fly-p"), g = pc?.getContext("2d"), large = side === "big" || side === "only";
  let sideAt = 0;
  function fromSide(now) {
    if (!pc || !ship || now - sideAt < (light || side === "only" ? 480 : 90)) return;
    const w = pc.clientWidth, h = pc.clientHeight, D = Math.min(2, devicePixelRatio || 1);
    if (!w || !h) return;
    sideAt = now;
    if (pc.width !== Math.round(w * D) || pc.height !== Math.round(h * D)) { pc.width = Math.round(w * D); pc.height = Math.round(h * D); }
    g.setTransform(D, 0, 0, D, 0, 0); g.clearRect(0, 0, w, h);
    const KM = large ? 12 : 8, alt = ship.ground + ship.up, run = track.filter((m) => flown - m.d < KM);
    if (run.length < 3) return;
    run.push({ x, y, h: ship.ground, a: alt, d: flown });
    if (colours) for (const m of run) if (m.told !== told) { m.told = told; m.wet = waterShare(marks, m.x, m.y, m.h - zero); }
    const L = large ? 46 : 2, R = large ? 20 : 8, T = large ? 16 : 8, B = large ? 18 : 5, long = Math.max(large ? 3 : 1.5, flown - run[0].d);
    const first = w - R - ((flown - run[0].d) / long) * (w - L - R), N = Math.max(3, Math.round((w - R - first) * (large ? 1 : 2))), list = evenGround(run, run[0].d, flown, N, large ? 3 : 4);
    let lo = Infinity, hi = -Infinity, top = 0;
    list.forEach((m, i) => { lo = Math.min(lo, m.h); hi = Math.max(hi, m.h, large ? m.a : m.h); if (m.h > list[top].h) top = i; });
    const peak = run.reduce((v, m) => Math.max(v, m.h), -Infinity); // the number is the measured one, not the rounded one
    // A little ground below the lowest place, so flat land and water have a body too.
    const tall = Math.max(large ? 120 : 60, hi - lo) * 1.1; lo -= tall / 11;
    const X = (i) => first + (i / (N - 1)) * (w - R - first), Y = (v) => h - B - ((v - lo) / tall) * (h - T - B), line = (f) => { g.beginPath(); list.forEach((m, i) => (i ? g.lineTo(X(i), Y(f(m))) : g.moveTo(X(i), Y(f(m))))); };
    const n = (v) => Math.round(v).toLocaleString("en"), say = (t, px, py, col, a) => { g.textAlign = a; g.fillStyle = col; g.fillText(t, px, py); };
    if (large) {
      g.font = "600 12px 'HUD Sans', 'Segoe UI', sans-serif"; g.textBaseline = "middle"; g.shadowColor = "#000"; g.shadowBlur = 3; g.lineWidth = 1;
      const step = [20, 50, 100, 200, 500, 1000, 2000].find((q) => (tall / q) * 24 <= h - T - B) ?? 5000;
      for (let v = Math.ceil((lo - zero) / step) * step; v + zero <= lo + tall; v += step) { const py = Y(v + zero); g.strokeStyle = v ? "rgba(140,205,240,.2)" : "rgba(90,180,255,.9)"; g.beginPath(); g.moveTo(L, py); g.lineTo(w - R, py); g.stroke(); say(v ? `${n(v)} m` : "Sea", L - 6, py, "#c3dbea", "right"); }
      const far = long > 6 ? 2 : 1;
      for (let k = far; k < long - 0.2; k += far) say(`${k} km`, w - R - (k / long) * (w - L - R), h - 7, "#c3dbea", "center");
      say("Now", w - R, h - 7, "#fff", "center");
      g.shadowBlur = 0;
    }
    // The ground, in blue or in its own colours.
    const under = g.createLinearGradient(0, T, 0, h - B);
    under.addColorStop(0, "rgba(90,195,255,.6)"); under.addColorStop(1, "rgba(60,150,230,.12)");
    const high2 = Math.max(400, hi - zero), body = () => { line((m) => m.h); g.lineTo(X(N - 1), h - B); g.lineTo(X(0), h - B); g.closePath(); g.fill(); };
    if (colours) {
      // One fill whose colours run into each other, instead of a stripe for every height.
      const across = g.createLinearGradient(first, 0, w - R, 0), steps = Math.min(90, N - 1);
      for (let k = 0; k <= steps; k++) { const m = list[Math.round((k / steps) * (N - 1))], dry = heatColour(0.12 + 0.88 * (Math.max(0, m.h - zero) / high2) ** 0.8, soil); across.addColorStop(k / steps, `rgb(${dry.map((v, i) => Math.round(mix(v, WATER[1][i], m.wet))).join()})`); }
      g.fillStyle = across;
    } else g.fillStyle = under;
    body();
    g.lineJoin = g.lineCap = "round"; g.strokeStyle = colours ? "#f4ead8" : "#bff0ff"; g.lineWidth = large ? 2 : 1.3; line((m) => m.h); g.stroke();
    if (colours) { g.strokeStyle = "#6cc6ff"; g.beginPath(); let on = false; list.forEach((m, i) => { if (m.wet > 0.5) on ? g.lineTo(X(i), Y(m.h)) : g.moveTo(X(i), Y(m.h)); on = m.wet > 0.5; }); g.stroke(); }
    const ex = w - R, ey = Y(list[N - 1].h);
    if (large) {
      g.setLineDash([2, 5]); g.strokeStyle = "rgba(255,255,255,.75)"; g.lineWidth = 1.4; line((m) => m.a); g.stroke();
      g.setLineDash([4, 4]); g.strokeStyle = "#e6fbff"; g.beginPath(); g.moveTo(ex, Y(alt)); g.lineTo(ex, ey); g.stroke(); g.setLineDash([]);
      const sy = Y(alt); g.fillStyle = "#a5e8ff"; g.strokeStyle = "#04101a"; g.lineWidth = 1; g.beginPath(); g.moveTo(ex + 13, sy); g.lineTo(ex - 8, sy - 7); g.lineTo(ex - 4, sy); g.lineTo(ex - 8, sy + 7); g.closePath(); g.fill(); g.stroke();
      // The highest ground on the way, unless the ship is right over it.
      if (ex - X(top) > 60 && list[top].h - lo > 30 + tall / 11) { g.shadowColor = "#000"; g.shadowBlur = 4; say(`▲ ${n(peak - zero)} m`, clamp(X(top), L + 30, w - R - 30), Math.max(8, Y(list[top].h) - 10), "#fff", "center"); g.shadowBlur = 0; }
    }
    g.fillStyle = "#fff"; g.beginPath(); g.arc(ex, ey, large ? 2.6 : 1.8, 0, 7); g.fill();
    if (!light && side !== "only") { const k = (now % 900) / 900; g.strokeStyle = `rgba(190,240,255,${(1 - k).toFixed(2)})`; g.lineWidth = 1; g.beginPath(); g.arc(ex, ey, 2 + k * 6, 0, 7); g.stroke(); }
  }
  function words() {
    if (!ship) return;
    const n = (v) => Math.round(v).toLocaleString("en");
    put("state", preview ? "Sample" : light ? "● Mapping" : "● Scanning"); put("up", `${n(ship.up)} m`); put("ground", `${n(ship.ground - zero)} m`); put("speed", `${n(ship.v)} m/s`);
    if (colours) { const wet = waterShare(marks, x, y, ship.ground - zero); put("kind", wet > 0.65 ? "Water" : wet < 0.35 ? "Ground" : "Water's edge"); }
    put("way", wayWords());
    put("flown", `This flight ${flown.toFixed(1)} km`);
    put("saved", preview ? "" : !place ? "" : place.known ? `On your map · /showlocation ${Math.max(0, Math.round((Date.now() - place.fix_ms) / 60000))} min ago` : place.calibrated ? "Mapping paused: type /showlocation" : "Not kept: calibrate this planet first");
  }

  // Shown only while you fly low: up after 2 s, away after 6 s without ground below.
  let shown = preview || everywhere, lowSince = 0, lowAt = -GRAVE;
  panel.hidden = !shown;
  const tick = () => {
    const now = performance.now();
    if (shown && !preview && !everywhere && now - lowAt > 6000) { shown = false; panel.hidden = true; }
    if (shown && now - drawnAt >= (side === "only" ? 240 : PAUSE)) { if (side === "only") drawnAt = now; else draw(now); fromSide(now); words(); }
    timer = shown ? requestAnimationFrame(tick) : 0;
  };
  const api = {
    /** The player's map of the planet changed ("no water", "fill with water"): show it now. */
    changed() { asked = Math.min(asked, performance.now() - 9_000); },
    /** Call with every telemetry frame. */
    frame(f) {
      const now = performance.now(), low = lowFlight(f, shown ? CAN : HIGH);
      if (!low) { lowSince = 0; return; }
      if (preview && sample) { clearInterval(sample); sample = 0; preview = false; ship = null; }
      lowSince ||= now; lowAt = now;
      update(low, f.vehicle?.state?.name, now);
      if (!shown && now - lowSince >= 2000 && (low.v > 15 || heights > 1)) { shown = true; panel.hidden = false; }
      if (shown) ask(now);
      if (shown && !timer) tick();
    },
  };
  // On the Overlays page: a made-up flight, there and back.
  let sample = 0;
  if (preview) {
    let t = 0;
    const hill = (a, b) => 520 + 420 * Math.sin(a * 0.9 + 1) * Math.cos(b * 0.55) + 260 * Math.sin(b * 0.8 + a * 0.3) + 90 * Math.sin(a * 2.3) * Math.sin(b * 1.9);
    sample = setInterval(() => {
      const now = performance.now(), leg = t % 320, back = Math.floor(t / 320) % 2 === 1; t++;
      const dir = (back ? Math.PI : 0) + (leg > 290 ? (back ? -1 : 1) * ((leg - 290) / 30) * Math.PI : 0.1 * Math.sin(t / 45));
      if (t > 1280) { t = 0; ship = null; }
      if (ship) way ??= { name: "Waypoint", x: 5, y: 9 };
      update({ up: 260 + 60 * Math.sin(t / 30), ground: colours ? Math.max(0, hill(x, y) - 420) : hill(x, y), v: 420, dir }, null, now);
    }, 100);
    tick();
  }
  return api;
}
