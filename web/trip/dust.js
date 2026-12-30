// Uncharted space on the space map (chart.js): it lies under a slow haze of space dust that is open where
// the player has been and along the journeys between. The dust belongs to space: it passes by as the map
// moves, and zooming in brings up finer clouds. The clouds and grains are drawn once, as tiles.

import { spread } from "./field.js";

const N = 256, GRAIN = 768; // pixels of a tile of clouds and of grains
/** Each (its colour comes from the star system, systems.js): seed, how thick the noise must be to show and to be full, how strong, pixels a tile takes, drift in pixels a second. */
const CLOUDS = [[37, 0.3, 0.6, 0.55, 1500, 6, -4], [11, 0.36, 0.66, 0.62, 1040, 5, 2], [23, 0.47, 0.72, 0.5, 760, -7, 3]];
const FRAME = 80; // ms between two pictures of the drifting dust
const OPENS = 1800; // ms until a new place is clear

const smooth = (a, b, x) => { const t = Math.max(0, Math.min(1, (x - a) / (b - a))); return t * t * (3 - 2 * t); };
const sheet = (w, h = w) => Object.assign(document.createElement("canvas"), { width: w, height: h });
const random = (s) => () => (s = (s * 16807) % 2147483647) / 2147483647;
const hash = (t) => { let h = 7; for (const c of String(t)) h = (Math.imul(h, 31) + c.charCodeAt(0)) | 0; return (Math.abs(h) % 2147483646) + 1; };

/** Cloudy noise from 0 to 1 that goes on at the other side. */
function noise(seed) {
  const rnd = random(seed), out = new Float32Array(N * N);
  let amp = 1, sum = 0;
  for (let cells = 4; cells <= 64; cells *= 2, amp *= 0.55) {
    const at = Float32Array.from({ length: cells * cells }, rnd), v = (i, j) => at[(j % cells) * cells + (i % cells)];
    sum += amp;
    for (let y = 0; y < N; y++) {
      const fy = (y / N) * cells, j = Math.floor(fy), b = smooth(0, 1, fy - j);
      for (let x = 0; x < N; x++) {
        const fx = (x / N) * cells, i = Math.floor(fx), a = smooth(0, 1, fx - i);
        out[y * N + x] += amp * ((v(i, j) * (1 - a) + v(i + 1, j) * a) * (1 - b) + (v(i, j + 1) * (1 - a) + v(i + 1, j + 1) * a) * b);
      }
    }
  }
  return out.map((v) => v / sum);
}

const made = new Map();
/** The tiles in these three colours. */
function makeTiles(colours) {
  const thick = noise(CLOUDS[1][0]);
  const clouds = CLOUDS.map(([seed, lo, hi, strong, side, dx, dy], i) => {
    const n = seed === CLOUDS[1][0] ? thick : noise(seed), img = sheet(N), c = img.getContext("2d"), d = c.createImageData(N, N), rgb = colours[i].split(",").map(Number);
    n.forEach((v, i) => d.data.set([...rgb, 255 * strong * smooth(lo, hi, v)], i * 4));
    c.putImageData(d, 0, 0);
    return { img, side, dx, dy };
  });
  // Three lots of grains that glimmer in turns.
  const rnd = random(5);
  const grains = [0, 1, 2].map((i) => {
    const img = sheet(GRAIN), c = img.getContext("2d");
    for (let k = 0; k < 700; k++) {
      const x = rnd() * GRAIN, y = rnd() * GRAIN, r = 0.6 + rnd() ** 3 * 1.7, b = rnd();
      c.globalAlpha = 0.12 + 0.88 * smooth(0.4, 0.62, thick[Math.floor((y / GRAIN) * N) * N + Math.floor((x / GRAIN) * N)]) * (0.4 + 0.6 * rnd());
      c.fillStyle = b > 0.72 ? "#ffe2b4" : b > 0.4 ? "#c7d6e6" : "#93a9c2";
      c.fillRect(x, y, r, r);
    }
    return { img, side: GRAIN, dx: [6, 4, 8][i], dy: [1, -1, 2][i], turn: i * 2.1 };
  });
  const soft = sheet(128), c = soft.getContext("2d"), g = c.createRadialGradient(64, 64, 0, 64, 64, 64);
  g.addColorStop(0, "#000"); g.addColorStop(0.5, "rgba(0,0,0,.92)"); g.addColorStop(1, "rgba(0,0,0,0)");
  c.fillStyle = g; c.fillRect(0, 0, 128, 128);
  return { clouds, grains, soft };
}

/** How far a point is from the line between two others. */
function off(p, a, b) {
  const x = b.x - a.x, y = b.y - a.y, t = Math.max(0, Math.min(1, ((p.x - a.x) * x + (p.y - a.y) * y) / (x * x + y * y || 1)));
  return Math.hypot(p.x - a.x - x * t, p.y - a.y - y * t);
}

/** The dust on this canvas; `alive()`: whether the map still shows. */
export function makeDust(canvas, alive) {
  const c = canvas.getContext("2d"), haze = sheet(1), mask = sheet(1), born = new Map();
  let tiles = null, v = null, raf = 0, last = 0, clear = false, shown = "", system = null;
  const moves = () => !document.documentElement.classList.contains("hud-off");
  /** How far a place is open, 0 to 1: what is new opens bit by bit. */
  const open = (key, now) => (moves() ? smooth(0, OPENS, now - born.get(key)) : 1);

  /** Fills `to` with a tile side by side, twice: one size fades into the next while zooming. */
  function lay(to, w, h, scale, { img, side, dx, dy }, now, alpha) {
    // Seen from above the middle of the map is the middle here; else the plane is turned and leans back.
    const [ex, ey] = spread(v).map((m) => m * v.k), [a, b, c1, d] = v.cam.matrix, level = Math.log2(side / v.k), n = Math.floor(level), f = level - n;
    for (const [size, much] of [[2 ** n * v.k, 1 - f], [2 ** (n + 1) * v.k, f]]) {
      if (much < 0.02) continue;
      const t = now / 1000, z = size / img.width, start = (p, e) => { const o = p + e; return ((o % size) + size) % size - size - e; };
      to.globalAlpha = alpha * much ** 0.7;
      const x = start(-v.x * v.k + dx * t, ex), y = start(v.y * v.k + dy * t, ey);
      to.setTransform(a * scale * z, b * scale * z, c1 * scale * z, d * scale * z, w / 2 + (a * x + c1 * y) * scale, h / 2 + (b * x + d * y) * scale);
      to.fillStyle = to.createPattern(img, "repeat");
      to.fillRect(0, 0, (ex - x) / z + 1, (ey - y) / z + 1);
      to.setTransform(1, 0, 0, 1, 0, 0);
    }
  }

  /** The openings, at half the size; true while one still grows. */
  function cut(now) {
    const m = mask.getContext("2d"), dab = (x, y, r) => { if (x > -r && y > -r && x < v.W + r && y < v.H + r) m.drawImage(tiles.soft, (x - r) / 2, (y - r) / 2, r, r); };
    let grows = false;
    clear = false;
    m.clearRect(0, 0, mask.width, mask.height);
    for (const { key, x, y, r: full } of v.places) {
      const o = open(key, now), r = full * o;
      if (o < 1) grows = true;
      if (r < 2) continue;
      if (Math.hypot(Math.max(x, v.W - x), Math.max(y, v.H - y)) < r * 0.45) { clear = true; return grows; } // right inside
      // Frayed, but the same way every time.
      const rnd = random(hash(key));
      m.globalAlpha = 1; dab(x, y, r * 0.8);
      m.globalAlpha = 0.75;
      for (let i = 0; i < 12; i++) { const a = i * 2.4 + rnd(), d = r * (0.35 + rnd() * 0.35), z = r * (0.45 + rnd() * 0.35); dab(x + Math.cos(a) * d, y + Math.sin(a) * d, z); }
    }
    m.globalAlpha = 0.8;
    for (const { key, a, b, r } of v.ways) {
      const o = open(key, now), long = Math.hypot(b.x - a.x, b.y - a.y), step = r * 0.55;
      if (o < 1) grows = true;
      if (!long) continue;
      // Only the part on the map: up close a journey is millions of pixels long.
      const mid = ((v.W / 2 - a.x) * (b.x - a.x) + (v.H / 2 - a.y) * (b.y - a.y)) / long, half = Math.hypot(v.W, v.H) / 2 + r;
      const from = Math.ceil(Math.max(0, mid - half) / step), to = Math.min(long * o, mid + half) / step, rnd = random(hash(`${key}/${from}`));
      for (let i = from; i <= to; i++) {
        const t = (i * step) / long, z = r * (0.75 + rnd() * 0.5), w = (rnd() - 0.5) * r * 0.7;
        dab(a.x + (b.x - a.x) * t - ((b.y - a.y) / long) * w, a.y + (b.y - a.y) * t + ((b.x - a.x) / long) * w, z);
      }
    }
    m.globalAlpha = 1;
    return grows;
  }

  function render(now) {
    c.clearRect(0, 0, v.W, v.H);
    if (clear || v.alpha < 0.01) return;
    const h = haze.getContext("2d"), t = moves() ? now : 0;
    h.clearRect(0, 0, haze.width, haze.height);
    for (const layer of tiles.clouds) lay(h, haze.width, haze.height, 0.5, layer, t, 1);
    c.globalAlpha = 1; c.drawImage(haze, 0, 0, v.W, v.H);
    for (const layer of tiles.grains) lay(c, v.W, v.H, 1, layer, t, 0.55 + 0.45 * Math.sin(t / 1100 + layer.turn));
    c.globalAlpha = 1;
    c.globalCompositeOperation = "destination-out"; c.drawImage(mask, 0, 0, v.W, v.H); c.globalCompositeOperation = "source-over";
  }

  function tick(now) {
    raf = 0;
    if (!v || !alive() || !moves()) return;
    if (now - last >= FRAME) { last = now; if (v.grows) v.grows = cut(now); render(now); }
    if (v.grows || (!clear && v.alpha >= 0.01)) raf = requestAnimationFrame(tick);
  }

  return {
    /** `view`: { system, x, y: the middle in metres, W, H in pixels, k pixels per metre, cam: how you look at it (camera.js), colours (systems.js), alpha,
     *  places: [{ key, x, y, r }] and ways: [{ key, a, b, r }] that are open, in pixels; keys: of all ways,
     *  also those left out because they lie on another; the one of a quantum trip under way is "trip" }. */
    paint(view) {
      const colours = view.colours.dust, set = colours.join("|");
      if (!made.has(set)) made.set(set, makeTiles(colours));
      tiles = made.get(set);
      const now = performance.now(), size = [Math.round(view.W), Math.round(view.H)];
      if (canvas.width !== size[0] || canvas.height !== size[1]) {
        [canvas.width, canvas.height] = size;
        for (const s of [haze, mask]) { s.width = Math.ceil(size[0] / 2); s.height = Math.ceil(size[1] / 2); }
      }
      if (view.system !== system) { system = view.system; born.clear(); }
      // A trip that ends becomes a journey, which is open already.
      const first = !born.size, arrived = v?.keys.includes("trip") && !view.keys.includes("trip");
      for (const { key } of view.places) if (!born.has(key)) born.set(key, first ? -OPENS : now);
      for (const key of view.keys) if (!born.has(key)) born.set(key, first || arrived || key === "trip" ? -OPENS : now);
      const key = JSON.stringify([view, view.cam.bear, view.cam.tip, size]), same = key === shown, grows = same && v.grows;
      v = view;
      v.grows = grows;
      // News from the game that changes nothing here: the dust just drifts on.
      if (!same) { shown = key; v.grows = cut(now); canvas.style.opacity = v.alpha.toFixed(2); render(now); }
      if (moves() && !raf) raf = requestAnimationFrame(tick);
    },
    stop() { cancelAnimationFrame(raf); raf = 0; },
    /** Where to write that this is uncharted: { x, y, a: how clearly }, at places that stay put in space. */
    labels() {
      if (!v || clear) return [];
      const m = 2 ** Math.ceil(Math.log2(430 / v.k)), out = [], [ex, ey] = spread(v);
      for (let i = Math.floor((v.x - ex) / m); i * m < v.x + ex; i++) {
        for (let j = Math.floor((v.y - ey) / m); j * m < v.y + ey; j++) {
          const rnd = random(hash(`${i}|${j}`)); rnd();
          const q = v.cam.to((i + 0.2 + 0.6 * rnd()) * m - v.x, (j + 0.2 + 0.6 * rnd()) * m - v.y), p = { x: v.W / 2 + q.x * v.k, y: v.H / 2 - q.y * v.k };
          const room = Math.min(...v.places.map((q) => Math.hypot(q.x - p.x, q.y - p.y) - q.r), ...v.ways.map((w) => off(p, w.a, w.b) - w.r)), a = smooth(5, 70, room) * v.alpha;
          if (a > 0.05) out.push({ ...p, a });
        }
      }
      return out;
    },
  };
}
